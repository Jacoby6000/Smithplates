use super::{Field, Model, SqlView};
use crate::{
    View, name, namespace,
    sql_ir::{Aggregate, Expression, Operand, Predicate, Query, Schema},
};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, hash_map::Entry};
use std::rc::Rc;

pub(super) const UNIT: &str = "smithy.api#Unit";
pub(super) const DERIVED: &str = "smithplates.codegen.sql#DerivedStruct";

pub(super) const TABLE: &str = "smithplates.codegen.sql#sqlTable";
pub(super) const PRIMARY: &str = "smithplates.codegen.sql#sqlPrimaryKey";
const CREATED: &str = "smithplates.codegen.sql#sqlCreatedTimestamp";
const UPDATED: &str = "smithplates.codegen.sql#sqlUpdatedTimestamp";
const UUID: &str = "smithplates.codegen.sql#sqlUuid";
const AUTO_UUID: &str = "smithplates.codegen.sql#sqlAutoUuid";

pub(super) fn has(shape: &Value, key: &str) -> bool {
    !shape["traits"][key].is_null()
}

pub(super) fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, m)| (k.as_str(), m))
}

pub(super) fn target(member: &Value) -> Result<&str, String> {
    member["target"]
        .as_str()
        .ok_or_else(|| "missing SQL member target".to_owned())
}

pub(super) fn required(member: &Value) -> bool {
    member["traits"].get("smithy.api#required").is_some()
}

pub(super) fn managed_timestamp(member: &Value) -> bool {
    has(member, CREATED) || has(member, UPDATED)
}

pub(super) fn generated(member: &Value) -> bool {
    has(member, AUTO_UUID)
        || has(member, "smithplates.codegen.sql#sqlAutoIncrement")
        || managed_timestamp(member)
}

pub(super) fn columns(shape: &Value) -> Vec<(&str, &Value)> {
    let mut columns: Vec<_> = members(shape).collect();
    if has(shape, TABLE) {
        // Unindexed members come first in declaration order.
        columns.sort_by_cached_key(|(_, m)| {
            m["traits"]["smithplates.codegen.sql#sqlColumnIndex"]["index"]
                .as_i64()
                .or_else(|| {
                    if has(m, UPDATED) {
                        Some(i64::from(i32::MAX))
                    } else if has(m, CREATED) {
                        Some(i64::from(i32::MAX) - 1)
                    } else {
                        None
                    }
                })
        });
    }
    columns
}

pub(super) struct Shapes<'a> {
    pub models: Vec<&'a str>,
    direct: BTreeSet<&'a str>,
    payload_tables: BTreeSet<&'a str>,
    pub aliases: BTreeSet<String>,
    pub enums: BTreeSet<&'a str>,
}

#[derive(Default, Clone)]
pub(super) struct Closure<'a> {
    models: BTreeSet<&'a str>,
    enums: BTreeSet<&'a str>,
    aliases: BTreeSet<String>,
    uses_uuid: bool,
}

impl<'a> Closure<'a> {
    fn tables(shapes: &'a Value, v: &SqlView<'_>) -> Result<Self, String> {
        let mut tables = Self::default();
        let mut pending = Vec::new();
        for (id, shape) in shapes.as_object().into_iter().flatten() {
            if shape["type"] == "structure" && has(shape, TABLE) {
                pending.push(id.as_str());
            }
        }
        tables.walk(shapes, pending, v)?;
        Ok(tables)
    }

    fn walk(
        &mut self,
        shapes: &'a Value,
        mut pending: Vec<&'a str>,
        v: &SqlView<'_>,
    ) -> Result<(), String> {
        let mut visited = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) || matches!(id, UNIT | DERIVED) {
                continue;
            }
            let shape = &shapes[id];
            let mut visit = |key: &str, member: &'a Value| -> Result<(), String> {
                let target = target(member)?;
                if v.uuid_member(member) {
                    if shapes[target]["type"] != "string" && target != "smithy.api#String" {
                        return Err(format!(
                            "{id}${key}: Python SQL UUID requires a string target, got {target}"
                        ));
                    }
                    self.uses_uuid = true;
                    if namespace(target) != "smithy.api" {
                        self.aliases.insert(name(target).into());
                    }
                }
                pending.push(target);
                Ok(())
            };
            match shape["type"].as_str() {
                Some("structure" | "union") => {
                    if !self.models.insert(id) {
                        continue;
                    }
                    for (key, member) in members(shape) {
                        visit(key, member)?;
                    }
                }
                Some("list" | "set") => visit("member", &shape["member"])?,
                Some("map") => {
                    if v.uuid_member(&shape["key"]) {
                        visit("key", &shape["key"])?;
                    }
                    visit("value", &shape["value"])?;
                }
                Some("string") if has(shape, UUID) => {
                    self.uses_uuid = true;
                    self.aliases.insert(name(id).into());
                }
                Some("enum" | "intEnum") => {
                    self.enums.insert(id);
                }
                None if namespace(id) != "smithy.api" => {
                    return Err(format!("undefined SQL shape {id}"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn operation_references(op: &Value) -> impl Iterator<Item = &Value> {
    [op.get("input"), op.get("output")]
        .into_iter()
        .flatten()
        .chain(op["errors"].as_array().into_iter().flatten())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ModelUse {
    Row,
    Operation,
    OperationAndPayloadTable,
}

impl<'a> Shapes<'a> {
    pub fn model_use(&self, id: &str) -> ModelUse {
        if !self.direct.contains(id) {
            ModelUse::Row
        } else if self.payload_tables.contains(id) {
            ModelUse::OperationAndPayloadTable
        } else {
            ModelUse::Operation
        }
    }

    pub fn collect(
        shapes: &'a Value,
        tables: &mut Option<Closure<'a>>,
        v: &SqlView<'_>,
        operations: &[&str],
    ) -> Result<Self, String> {
        let service = v.service;
        let mut models = Vec::new();
        let mut direct = BTreeSet::new();
        let mut pending = Vec::new();
        // Operation-bound structures and errors precede the sorted table closure.
        for &id in operations {
            let op = &shapes[id];
            for reference in operation_references(op) {
                let id = target(reference)?;
                if matches!(id, UNIT | DERIVED) {
                    continue;
                }
                if matches!(shapes[id]["type"].as_str(), Some("structure" | "union"))
                    && direct.insert(id)
                {
                    models.push(id);
                }
                pending.push(id);
            }
        }
        let mut all = match tables {
            Some(tables) => tables.clone(),
            slot => slot.insert(Closure::tables(shapes, v)?).clone(),
        };
        all.walk(shapes, pending, v)?;
        validate_aliases(v, operations, &all)?;
        models.extend(all.models.difference(&direct));
        // The shared table closure can include unions from other services.
        // Their validators need local enum modules even in a filtered output.
        let mut payloads = Closure::default();
        let unions = models
            .iter()
            .copied()
            .filter(|id| shapes[*id]["type"] == "union")
            .collect();
        payloads.walk(shapes, unions, v)?;
        all.enums
            .retain(|id| namespace(id) == namespace(service) || payloads.enums.contains(id));
        payloads.models.retain(|id| has(&shapes[*id], TABLE));
        Ok(Self {
            models,
            direct,
            payload_tables: payloads.models,
            aliases: all.aliases,
            enums: all.enums,
        })
    }
}

// UUID aliases are module globals shared by annotations and runtime codecs.
fn validate_aliases(v: &SqlView<'_>, operations: &[&str], all: &Closure<'_>) -> Result<(), String> {
    const BUILTINS: &[&str] = &[
        "bool",
        "bytes",
        "dict",
        "float",
        "int",
        "list",
        "object",
        "str",
        "tuple",
        "enumerate",
        "isinstance",
        "len",
        "sorted",
        "super",
        "type",
        "RuntimeError",
        "TypeError",
        "ValueError",
    ];
    const BINDINGS: &[&str] = &[
        "annotations",
        "Protocol",
        "TypeVar",
        "T",
        "cast",
        "override",
        "_Mapping",
        "datetime",
        "timezone",
        "Decimal",
        "json",
        "sqlite3",
        "aiosqlite",
        "psycopg",
        "Jsonb",
        "class_row",
        "dict_row",
        "run",
        "_otel_db",
    ];
    if all.aliases.is_empty() {
        return Ok(());
    }
    let service = v.service;
    let conflict = |alias: &str| {
        format!(
            "{service}: SQL UUID alias {alias} conflicts with a generated Python binding; rename the string shape"
        )
    };
    let classes = ["ServiceProtocol", "AiosqliteService", "PsycopgService"]
        .map(|suffix| format!("{}{suffix}", name(service)));
    let results = operations
        .iter()
        .filter(|id| v.shape(id)["output"]["target"] == DERIVED)
        .map(|id| format!("{}Result", name(id)));
    for symbol in classes.into_iter().chain(results) {
        if all.aliases.contains(&symbol) {
            return Err(conflict(&symbol));
        }
    }
    for id in all.models.iter().chain(&all.enums) {
        if all.aliases.contains(name(id)) {
            return Err(conflict(name(id)));
        }
    }
    for alias in &all.aliases {
        if (alias.starts_with("__") && alias.ends_with("__"))
            || (alias != "id" && v.strategy.class(alias) != *alias)
        {
            return Err(format!(
                "{service}: SQL UUID alias {alias} is a reserved Python name; rename the string shape"
            ));
        }
        if BUILTINS.contains(&alias.as_str()) {
            return Err(format!(
                "{service}: SQL UUID alias {alias} shadows a Python builtin"
            ));
        }
        if BINDINGS.contains(&alias.as_str()) || v.methods.contains(alias) {
            return Err(conflict(alias));
        }
    }
    Ok(())
}

pub(crate) fn uuid_type(v: &SqlView<'_>, id: &str, member: &Value) -> Option<String> {
    (has(v.shape(id), UUID) || v.uuid_member(member)).then(|| {
        if namespace(id) == "smithy.api" {
            format!("{}.UUID", v.uuid_module)
        } else {
            name(id).into()
        }
    })
}

pub(crate) fn uuid_key(v: &SqlView<'_>, shape: &Value) -> Option<String> {
    let key = &shape["key"];
    uuid_type(v, key["target"].as_str()?, key)
}

fn sparse(shape: &Value, member: &Value, slot: &Value) -> bool {
    [shape, member, slot]
        .iter()
        .any(|s| has(s, "smithy.api#sparse"))
}

// Cache only the target closure. The referring member can independently
// supply UUID, foreign-key and sparse traits.
#[derive(Default)]
struct UuidPresence<'a>(HashMap<&'a str, bool>);

impl<'a> UuidPresence<'a> {
    fn contains(
        &mut self,
        shapes: &'a Value,
        id: &'a str,
        v: &SqlView<'_>,
    ) -> Result<bool, String> {
        match self.0.entry(id) {
            Entry::Occupied(entry) => Ok(*entry.get()),
            Entry::Vacant(entry) => {
                let mut closure = Closure::default();
                closure.walk(shapes, vec![id], v)?;
                Ok(*entry.insert(closure.uses_uuid))
            }
        }
    }
}

// Collection codecs follow the column, including sparse elements. Alias names
// can differ, but a UUID must occur at the same depth in the same containers.
fn compatible_projection<'a>(
    v: &SqlView<'_>,
    shapes: &'a Value,
    mut column: &'a Value,
    mut field: &'a Value,
    presence: &mut UuidPresence<'a>,
) -> Result<bool, String> {
    let mut seen = BTreeSet::new();
    loop {
        let (left, right) = (target(column)?, target(field)?);
        let (a, b) = (v.uuid_member(column), v.uuid_member(field));
        if a || b {
            return Ok(a == b);
        }
        let (source, output) = (&shapes[left], &shapes[right]);
        let kind = source["type"].as_str();
        let collection = matches!(kind, Some("list" | "map" | "set"));
        let child = if kind == Some("map") {
            "value"
        } else {
            "member"
        };
        let same_sparsity = !collection
            || sparse(source, column, &source[child]) == sparse(output, field, &output[child]);
        if left == right && same_sparsity {
            return Ok(true);
        }
        if collection && kind == output["type"].as_str() && same_sparsity {
            if kind == Some("map") && v.uuid_member(&source["key"]) != v.uuid_member(&output["key"])
            {
                return Ok(false);
            }
            if !seen.insert(left) {
                return Err(format!("recursive SQL collection {left}"));
            }
            column = &source[child];
            field = &output[child];
        } else {
            return Ok(
                !presence.contains(shapes, left, v)? && !presence.contains(shapes, right, v)?
            );
        }
    }
}

pub(crate) type Projection = Rc<BTreeSet<String>>;
pub(crate) type Projections<'a> = HashMap<&'a str, Projection>;

pub(super) fn projections<'a>(
    v: &SqlView<'_>,
    shapes: &'a Value,
    ops: &[&str],
    sql: &Schema,
) -> Result<Projections<'a>, String> {
    // Keep negative bindings until every use of a shared structure has agreed.
    let mut bindings = HashMap::new();
    let mut presence = UuidPresence::default();
    let mut bind = |owner: &'a str,
                    key: &str,
                    source: Option<(&str, &str)>,
                    returning: bool|
     -> Result<(), String> {
        let shape = &shapes[owner];
        let member = &shape["members"][key];
        let declared = v.uuid_member(member);
        let uuid = if let Some((table, name)) = source {
            let column = &shapes[table]["members"][name];
            let uuid = v.uuid_member(column);
            if returning
                && nullable(column)
                && !member_optional(shape, member)
                && (uuid || presence.contains(shapes, target(column)?, v)?)
            {
                return Err(format!(
                    "{owner}${key}: nullable UUID column {table}${name} requires an optional insert result field"
                ));
            }
            let infer = uuid && !has(shape, TABLE) && shapes[target(member)?]["type"] == "string";
            if !infer && !compatible_projection(v, shapes, column, member, &mut presence)? {
                return Err(format!(
                    "{owner}${key}: incompatible UUID mapping for {table}"
                ));
            }
            uuid
        } else {
            if declared {
                return Err(format!(
                    "{owner}${key}: incompatible UUID mapping for numeric input"
                ));
            }
            false
        };
        let infer = uuid && !declared;
        if bindings
            .insert((owner, key.to_owned()), infer)
            .is_some_and(|previous| previous != infer)
        {
            return Err(format!(
                "{owner}${key}: conflicting UUID columns for shared SQL structure"
            ));
        }
        Ok(())
    };
    for &id in ops {
        let op = &shapes[id];
        let input = op["input"]["target"].as_str().unwrap_or(UNIT);
        if let Some(Query::Update { table, .. }) = sql.queries.get(input) {
            for (key, _) in members(&shapes[input]) {
                bind(input, key, Some((table, key)), false)?;
            }
        }
        if let Some(Query::Insert {
            table, returning, ..
        }) = sql.queries.get(id)
        {
            let output = target(&op["output"])?;
            if shapes[output]["type"] == "structure" {
                for key in returning {
                    bind(output, key, Some((table, key)), true)?;
                }
            }
        }
        if let Some(Query::Select(select)) = sql.queries.get(id) {
            for Predicate::Equal(left, right) in select.predicates.iter().chain(&select.having) {
                let (key, other) = match (left, right) {
                    (Operand::Input(key), other) | (other, Operand::Input(key)) => (key, other),
                    _ => continue,
                };
                let column = match other {
                    Operand::Input(_) => continue,
                    Operand::Column(c) => Some(c),
                    Operand::Projection(alias) => select
                        .projections
                        .iter()
                        .find(|p| p.alias == *alias)
                        .and_then(|p| match &p.expression {
                            Expression::CountAll
                            | Expression::Aggregate(Aggregate::Count | Aggregate::Avg, _) => None,
                            Expression::Column(c) | Expression::Aggregate(_, c) => Some(c),
                        }),
                };
                let source = column
                    .map(|c| select.column(sql, c))
                    .transpose()?
                    .map(|(table, col)| (table, col.member.as_str()));
                bind(input, key, source, false)?;
            }
            for key in select.limit_input.iter().chain(&select.offset_input) {
                bind(input, key, None, false)?;
            }
        }
    }
    let mut fields = Projections::new();
    for ((owner, key), infer) in bindings {
        if infer {
            Rc::make_mut(fields.entry(owner).or_default()).insert(key);
        }
    }
    Ok(fields)
}

pub(crate) fn member_optional(shape: &Value, member: &Value) -> bool {
    if has(shape, TABLE) {
        nullable(member)
    } else {
        shape["type"] != "union" && !required(member)
    }
}

pub(super) fn model(
    v: &SqlView<'_>,
    id: &str,
    usage: ModelUse,
    projection: Option<&Projection>,
) -> Result<Model, String> {
    let shape = v.shape(id);
    let fields = if usage != ModelUse::Row {
        members(shape).collect()
    } else {
        columns(shape)
    };
    let fields = fields
        .into_iter()
        .map(|(key, member)| {
            Ok(Field {
                name: key.to_owned(),
                ty: projected_type(
                    v,
                    target(member)?,
                    member,
                    member_optional(shape, member),
                    usage,
                    projection.is_some_and(|p| p.contains(key)),
                    &|alias| shape["members"].get(alias).is_some(),
                )?,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Model {
        name: name(id).to_owned(),
        fields,
    })
}

fn nullable(member: &Value) -> bool {
    !required(member) && !has(member, PRIMARY) && !generated(member)
}

pub(super) fn parameter(v: &SqlView<'_>, key: &str, member: &Value) -> Result<Field, String> {
    Ok(Field {
        name: key.to_owned(),
        ty: annotation(v, target(member)?, member, nullable(member), &|_| false)?,
    })
}

pub(crate) fn input_type(
    v: &SqlView<'_>,
    shape: &Value,
    key: &str,
    member: &Value,
    projection: Option<&Projection>,
) -> Result<String, String> {
    projected_type(
        v,
        target(member)?,
        member,
        member_optional(shape, member),
        ModelUse::Row,
        projection.is_some_and(|p| p.contains(key)),
        &|_| false,
    )
}

fn projected_type(
    v: &SqlView<'_>,
    id: &str,
    member: &Value,
    optional: bool,
    usage: ModelUse,
    inferred_uuid: bool,
    shadowed: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    let mut ty = if inferred_uuid {
        format!("{}.UUID", v.uuid_module)
    } else {
        python_type(v, id, member, usage, shadowed, &mut Vec::new())?
    };
    if optional {
        ty.push_str(" | None");
    }
    Ok(ty)
}

pub(crate) fn annotation(
    v: &SqlView<'_>,
    id: &str,
    member: &Value,
    optional: bool,
    shadowed: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    projected_type(v, id, member, optional, ModelUse::Row, false, shadowed)
}

fn timestamp_format<'a>(member: &'a Value, shape: &'a Value) -> Option<&'a str> {
    member["traits"]
        .get("smithy.api#timestampFormat")
        .or_else(|| shape["traits"].get("smithy.api#timestampFormat"))
        .and_then(Value::as_str)
}

/// Operation-bound dataclasses expose scalar epoch timestamps as floats.
pub(crate) fn json_epoch_seconds(v: &View<'_>, owner: &str, member: &Value) -> bool {
    let id = member["target"].as_str().unwrap_or_default();
    let shape = v.shape(id);
    (shape["type"] == "timestamp" || id == "smithy.api#Timestamp")
        && timestamp_format(member, shape) == Some("epoch-seconds")
        && v.operations
            .iter()
            .any(|op| operation_references(v.shape(op)).any(|slot| slot["target"] == owner))
}

// Direct service models use Smithy timestamp metadata.
// Query parameters and synthesized rows use SQL types and datetime timestamps.
fn python_type<'a>(
    v: &'a SqlView<'_>,
    id: &'a str,
    member: &Value,
    usage: ModelUse,
    shadowed: &dyn Fn(&str) -> bool,
    stack: &mut Vec<&'a str>,
) -> Result<String, String> {
    let shape = v.shape(id);
    if id == UNIT {
        return Ok(if usage == ModelUse::Row {
            "None"
        } else {
            "str"
        }
        .into());
    }
    let qualify = |ty: String| {
        if shadowed(&ty) {
            format!("{}.UUID", v.uuid_module)
        } else {
            ty
        }
    };
    if let Some(ty) = uuid_type(v, id, member) {
        if shape["type"] != "string" {
            return Err(format!("@sqlUuid requires a string target, got {id}"));
        }
        return Ok(qualify(ty));
    }
    let kind = shape["type"].as_str().unwrap_or("");
    // SQL declarations and repository imports use the shape name verbatim.
    // Applying the general Python naming strategy here would turn id into id_.
    if matches!(kind, "structure" | "union" | "enum" | "intEnum") {
        return Ok(name(id).to_owned());
    }
    if matches!(kind, "list" | "set" | "map") {
        if stack.contains(&id) {
            return Err(format!("recursive SQL collection {id}"));
        }
        stack.push(id);
        let map = kind == "map";
        let inner = &shape[if map { "value" } else { "member" }];
        let mut ty = python_type(v, target(inner)?, inner, usage, shadowed, stack)?;
        stack.pop();
        if sparse(shape, member, inner) {
            ty.push_str(" | None");
        }
        return Ok(if map {
            let key_ty = uuid_key(v, shape).map_or_else(|| "str".into(), qualify);
            format!("dict[{key_ty}, {ty}]")
        } else {
            format!("list[{ty}]")
        });
    }
    if kind == "timestamp" || id == "smithy.api#Timestamp" {
        return match timestamp_format(member, shape) {
            // SQL selects return datetime; decoded JSON uses numeric epoch seconds.
            Some("epoch-seconds") if stack.is_empty() => Ok(match usage {
                ModelUse::Row => "datetime",
                ModelUse::Operation => "float",
                ModelUse::OperationAndPayloadTable => "float | datetime",
            }
            .into()),
            Some("epoch-seconds" | "date-time") | None => Ok("datetime".into()),
            Some(other) => Err(format!("unsupported SQL timestamp format {other} on {id}")),
        };
    }
    if kind.is_empty() {
        return Err(format!("undefined SQL type {id}"));
    }
    Ok(v.strategy.render_type(v.model, id, false))
}
