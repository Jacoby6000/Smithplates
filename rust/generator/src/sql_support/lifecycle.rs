use super::{migration_directory, samples, seeds};
use crate::{View, name, namespace, sql_models::SqlView};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Template)]
#[template(path = "sql_support/integration.py.askama", escape = "none")]
pub(super) struct Integration<'a> {
    plan: &'a Plan<'a>,
    service: &'a str,
    dialect: &'a str,
    class: String,
    fixture: String,
    imports: String,
    extra_imports: &'a BTreeSet<String>,
    migration_class: &'static str,
    migration_module: String,
    directory: String,
    setup: Vec<String>,
}

// Preserve the flat template fields for bundled and editable pages.
impl<'a> std::ops::Deref for Integration<'a> {
    type Target = Plan<'a>;

    fn deref(&self) -> &Self::Target {
        self.plan
    }
}

pub(super) struct Plan<'a> {
    table: String,
    caller_key: Option<samples::Field<'a>>,
    imports: Imports,
    joined: bool,
    insert: Call,
    key: &'a str,
    key_type: String,
    select: String,
    result: String,
    update: Option<Call>,
    delete: Option<Call>,
    assertions: Vec<String>,
    updated_assertions: Vec<String>,
    committed_assertions: Vec<String>,
}

struct Call {
    method: String,
    args: String,
    accessor: String,
}

crate::expose!(Integration<'_> {
    service, dialect, class, fixture, imports, extra_imports, migration_class, migration_module,
    directory, setup, insert, key, key_type, select, result, update, delete, assertions, updated_assertions,
    committed_assertions
});
crate::expose!(Call {
    method,
    args,
    accessor
});

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Insert,
    Select,
    Update,
    Delete,
}

#[derive(Clone, Copy)]
struct Operation<'a> {
    id: &'a str,
    table: &'a str,
    kind: Kind,
    joined: bool,
    input: &'a str,
    output: &'a str,
}

impl<'a> Operation<'a> {
    fn parse(id: &'a str, op: &'a Value) -> Option<Self> {
        let (kind, query) = [
            (Kind::Insert, "smithplates.codegen.sql#sqlDeriveInsert"),
            (Kind::Update, "smithplates.codegen.sql#sqlDeriveUpdate"),
            (Kind::Delete, "smithplates.codegen.sql#sqlDeriveDelete"),
            (Kind::Select, "smithplates.codegen.sql#sqlDeriveSelectOne"),
        ]
        .into_iter()
        .find_map(|(kind, key)| op["traits"].get(key).map(|q| (kind, q)))?;
        Some(Self {
            id,
            kind,
            table: query["targetTable"].as_str()?,
            joined: query["joins"]
                .as_array()
                .is_some_and(|joins| !joins.is_empty()),
            input: op["input"]["target"].as_str().unwrap_or("smithy.api#Unit"),
            output: op["output"]["target"].as_str().unwrap_or("smithy.api#Unit"),
        })
    }

    fn parameters(self, shapes: &Value) -> Vec<samples::Field<'_>> {
        let derived = self.input == "smithplates.codegen.sql#DerivedStruct";
        let mut fields = samples::fields(&shapes[if derived { self.table } else { self.input }]);
        if derived {
            match self.kind {
                Kind::Insert => fields.retain(|f| !f.managed()),
                Kind::Update => {
                    fields.retain(|f| !f.timestamp());
                    fields.sort_by_key(|f| f.primary());
                }
                _ => fields.retain(|f| f.primary()),
            }
        }
        fields
    }

    fn call(self, v: &View<'_>, args: String) -> Call {
        let output = v.shape(self.output);
        let field = output["members"].as_object().and_then(|members| {
            if output["type"] != "structure" {
                return None;
            }
            if self.kind == Kind::Insert {
                for key in samples::fields(v.shape(self.table)) {
                    if key.primary() && members.contains_key(key.name) {
                        return Some(key.name);
                    }
                }
            }
            members.keys().next().map(String::as_str)
        });
        Call {
            method: v.strategy.function(name(self.id)),
            args,
            accessor: field.map_or_else(String::new, |f| format!(".{f}")),
        }
    }
}

pub(super) fn eligible(v: &View<'_>) -> bool {
    !lifecycle(v).is_empty()
}

// Keep declaration order when several operations serve the same role.
fn operations<'a>(v: &'a View<'_>) -> Vec<Operation<'a>> {
    let mut selected: HashSet<_> = v.operations.iter().map(String::as_str).collect();
    let mut ids: Vec<_> = v.shape(v.service)["operations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|op| op["target"].as_str())
        .filter(|id| selected.contains(id))
        .collect();
    for id in &ids {
        selected.remove(id);
    }
    for id in v.operations {
        if selected.remove(id.as_str()) {
            ids.push(id);
        }
    }
    ids.into_iter()
        .filter_map(|id| Operation::parse(id, v.shape(id)))
        .collect()
}

fn lifecycle<'a>(v: &'a View<'_>) -> Vec<Operation<'a>> {
    let mut tables: Vec<Vec<Operation<'a>>> = Vec::new();
    let mut indices = HashMap::new();
    for op in operations(v) {
        // A result projected without the key cannot identify the inserted row.
        if op.kind == Kind::Insert && v.shape(op.output)["type"] == "structure" {
            let output = &v.shape(op.output)["members"];
            if samples::fields(v.shape(op.table))
                .iter()
                .any(|f| f.primary() && output.get(f.name).is_none())
            {
                continue;
            }
        }
        let index = indices.entry(op.table).or_insert_with(|| {
            tables.push(Vec::new());
            tables.len() - 1
        });
        tables[*index].push(op);
    }
    tables
        .into_iter()
        .rev()
        .filter(|group| {
            group.iter().any(|op| op.kind == Kind::Insert)
                && group.iter().any(|op| op.kind == Kind::Select)
                && samples::fields(v.shape(group[0].table))
                    .iter()
                    .filter(|f| f.primary())
                    .count()
                    == 1
        })
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

fn directory(v: &View<'_>) -> String {
    let depth = namespace(v.service)
        .split('.')
        .filter(|s| !s.is_empty())
        .count()
        + 2;
    let default = format!("db/migrations/{}", v.variant);
    let mut path = format!("Path(__file__).resolve().parents[{depth}]");
    for part in migration_directory(v)
        .unwrap_or(&default)
        .trim_end_matches(['/', '\\'])
        .split('/')
        .filter(|s| !s.is_empty())
    {
        path.push_str(&format!(" / {}", Value::from(part)));
    }
    path
}

#[derive(Default)]
pub(super) struct Imports {
    pub models: BTreeSet<String>,
    pub enums: BTreeSet<String>,
    pub extra: BTreeSet<String>,
}

impl Imports {
    pub(super) fn uuid_type(&mut self, v: &SqlView<'_>) -> String {
        let module = &v.uuid_module;
        self.extra.insert(if module == "uuid" {
            "import uuid".into()
        } else {
            format!("import uuid as {module}")
        });
        format!("{module}.UUID")
    }

    fn local(
        &self,
        v: &View<'_>,
        module: &str,
        implementation: &str,
        class: &str,
        joined: Option<&str>,
    ) -> String {
        let mut blocks = BTreeMap::new();
        if !self.models.is_empty() {
            let names = self
                .models
                .iter()
                .map(|s| format!("    {s},\n"))
                .collect::<String>();
            blocks.insert(format!("models.{module}_models"), format!("(\n{names})"));
        }
        if let Some(result) = joined {
            blocks.insert(format!("{module}_protocol"), format!("(\n    {result},\n)"));
        }
        for class in &self.enums {
            blocks.insert(crate::sql_models::enum_module(v, class), class.clone());
        }
        blocks.insert(
            format!("{}.{module}_{implementation}", v.variant),
            class.to_owned(),
        );
        blocks
            .into_iter()
            .map(|(path, names)| format!("from {}.{path} import {names}", v.package))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(super) fn build<'a>(v: &SqlView<'_>, shapes: &'a Value) -> Result<Option<Plan<'a>>, String> {
    let ops = lifecycle(v);
    let find = |kind| ops.iter().copied().find(|op| op.kind == kind);
    let (Some(insert), Some(select)) = (find(Kind::Insert), find(Kind::Select)) else {
        return Ok(None);
    };
    let mut imports = Imports::default();
    let primary = samples::fields(&shapes[insert.table])
        .into_iter()
        .find(|f| f.primary())
        .ok_or_else(|| format!("missing primary key on {}", insert.table))?;
    let key = primary.name;
    let uuid = v.uuid_member(primary.member);
    let enum_key = matches!(
        v.shape(primary.target())["type"].as_str(),
        Some("enum" | "intEnum")
    );
    let key_type = if uuid {
        imports.uuid_type(v)
    } else if enum_key {
        name(primary.target()).into()
    } else {
        "str".into()
    };
    let result = if select.joined {
        format!("{}Result", name(select.id))
    } else {
        let class = name(select.output);
        imports.models.insert(class.to_owned());
        class.to_owned()
    };
    let params = insert.parameters(shapes);
    let caller_key = ((uuid || enum_key) && !primary.managed())
        .then_some(primary)
        .or_else(|| {
            params
                .iter()
                .copied()
                .find(|f| f.unique() && !f.optional() && v.uuid_member(f.member))
        });
    let initial = samples::sample(v, &params, false, &mut imports)?;
    let mut updated_assertions = Vec::new();
    let update = if let Some(op) = find(Kind::Update) {
        let mut values = op.parameters(shapes);
        values.retain(|f| f.name != key);
        let mut updated = samples::sample(v, &values, true, &mut imports)?;
        updated_assertions = if values.is_empty() {
            samples::sample(v, &params, true, &mut imports)?.assertions
        } else {
            updated.assertions
        };
        updated.arguments.push(format!("{key}=entity_id"));
        Some(op.call(v, updated.arguments.join(", ")))
    } else {
        None
    };
    Ok(Some(Plan {
        table: insert.table.to_owned(),
        caller_key,
        imports,
        joined: select.joined,
        insert: insert.call(v, initial.arguments.join(", ")),
        key,
        key_type,
        select: v.strategy.function(name(select.id)),
        result,
        update,
        delete: find(Kind::Delete).map(|op| op.call(v, format!("{key}=entity_id"))),
        committed_assertions: initial
            .assertions
            .iter()
            .map(|s| s.replace("fetched.", "fetched_after_commit."))
            .collect(),
        assertions: initial.assertions,
        updated_assertions,
    }))
}

impl Plan<'_> {
    pub(super) fn integration<'a>(&'a self, v: &'a SqlView<'_>) -> Result<Integration<'a>, String> {
        let (driver, suffix, migration_driver, migration_class) = match v.variant {
            "postgres" => (
                "psycopg",
                "PsycopgService",
                "psycopg",
                "PsycopgMigrationService",
            ),
            "sqlite" => (
                "aiosqlite",
                "AiosqliteService",
                "sqlite",
                "SqliteMigrationService",
            ),
            key => return Err(format!("unsupported SQL dialect {key}")),
        };
        let class = format!("{}{suffix}", name(v.service));
        let module = v.strategy.member(name(v.service));
        let joined = self.joined.then_some(self.result.as_str());
        Ok(Integration {
            plan: self,
            service: v.service,
            dialect: v.variant,
            fixture: format!("{module}_service"),
            imports: self.imports.local(v, &module, driver, &class, joined),
            extra_imports: &self.imports.extra,
            class,
            migration_class,
            migration_module: format!("{}.{}.{migration_driver}_migrations", v.package, v.variant),
            directory: directory(v),
            setup: seeds::statements(v, &self.table, self.caller_key)?,
        })
    }
}
