use super::{Field, Model};
use crate::{View, ddl::uuid_member, name, namespace};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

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
    pub direct: BTreeSet<&'a str>,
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
    fn tables(shapes: &'a Value) -> Result<Self, String> {
        let mut tables = Self::default();
        let mut pending = Vec::new();
        for (id, shape) in shapes.as_object().into_iter().flatten() {
            if shape["type"] == "structure" && has(shape, TABLE) {
                pending.push(id.as_str());
            }
        }
        tables.walk(shapes, pending)?;
        Ok(tables)
    }

    fn walk(&mut self, shapes: &'a Value, mut pending: Vec<&'a str>) -> Result<(), String> {
        let mut visited = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) || matches!(id, UNIT | DERIVED) {
                continue;
            }
            let shape = &shapes[id];
            let mut visit = |member: &'a Value| -> Result<(), String> {
                let target = target(member)?;
                if uuid_member(shapes, member) {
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
                    for (_, member) in members(shape) {
                        visit(member)?;
                    }
                }
                Some("list" | "set") => visit(&shape["member"])?,
                Some("map") => visit(&shape["value"])?,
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

impl<'a> Shapes<'a> {
    pub fn collect(
        shapes: &'a Value,
        tables: &mut Option<Closure<'a>>,
        service: &str,
        operations: &[&str],
    ) -> Result<Self, String> {
        let mut models = Vec::new();
        let mut direct = BTreeSet::new();
        let mut pending = Vec::new();
        // Operation-bound structures and errors precede the sorted table closure.
        for &id in operations {
            let op = &shapes[id];
            for reference in [op.get("input"), op.get("output")]
                .into_iter()
                .flatten()
                .chain(op["errors"].as_array().into_iter().flatten())
            {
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
            slot => slot.insert(Closure::tables(shapes)?).clone(),
        };
        all.walk(shapes, pending)?;
        // Aliases are module globals in both annotations and runtime codecs.
        for alias in &all.aliases {
            if matches!(
                alias.as_str(),
                "bool"
                    | "bytes"
                    | "dict"
                    | "float"
                    | "int"
                    | "list"
                    | "object"
                    | "str"
                    | "tuple"
                    | "enumerate"
                    | "isinstance"
                    | "len"
                    | "sorted"
                    | "super"
                    | "type"
                    | "RuntimeError"
                    | "TypeError"
                    | "ValueError"
            ) {
                return Err(format!(
                    "{service}: SQL UUID alias {alias} shadows a Python builtin"
                ));
            }
        }
        models.extend(all.models.difference(&direct));
        all.enums.retain(|id| namespace(id) == namespace(service));
        Ok(Self {
            models,
            direct,
            aliases: all.aliases,
            enums: all.enums,
        })
    }
}

pub(crate) fn uuid_module(v: &View<'_>) -> String {
    let mut binding = String::from("uuid");
    if let Some(shapes) = v.model["shapes"].as_object() {
        while shapes.keys().any(|id| name(id) == binding) {
            binding.push('_');
        }
    }
    binding
}

pub(crate) fn uuid_type(v: &View<'_>, id: &str, member: &Value) -> Option<String> {
    (has(v.shape(id), UUID) || uuid_member(&v.model["shapes"], member)).then(|| {
        if namespace(id) == "smithy.api" {
            format!("{}.UUID", uuid_module(v))
        } else {
            name(id).into()
        }
    })
}

// Collection codecs follow the column, including sparse elements. Alias names
// can differ, but a UUID must occur at the same depth in the same containers.
fn compatible_projection<'a>(
    shapes: &'a Value,
    mut column: &'a Value,
    mut field: &'a Value,
) -> Result<bool, String> {
    let mut seen = BTreeSet::new();
    loop {
        let (left, right) = (target(column)?, target(field)?);
        let (a, b) = (uuid_member(shapes, column), uuid_member(shapes, field));
        if a || b || left == right {
            return Ok(a == b);
        }
        let (source, output) = (&shapes[left], &shapes[right]);
        let kind = source["type"].as_str();
        if matches!(kind, Some("list" | "map" | "set"))
            && kind == output["type"].as_str()
            && has(source, "smithy.api#sparse") == has(output, "smithy.api#sparse")
        {
            if !seen.insert(left) {
                return Err(format!("recursive SQL collection {left}"));
            }
            let child = if kind == Some("map") {
                "value"
            } else {
                "member"
            };
            column = &source[child];
            field = &output[child];
        } else {
            let mut closure = Closure::default();
            closure.walk(shapes, vec![left, right])?;
            return Ok(!closure.uses_uuid);
        }
    }
}

/// A shared insert wrapper must describe the same UUID fields for every RETURNING clause.
pub(super) fn insert_tables<'a>(
    shapes: &'a Value,
    ops: &[&str],
) -> Result<HashMap<&'a str, &'a str>, String> {
    let mut tables = HashMap::new();
    for &id in ops {
        let op = &shapes[id];
        let Some(table) =
            op["traits"]["smithplates.codegen.sql#sqlDeriveInsert"]["targetTable"].as_str()
        else {
            continue;
        };
        let output = target(&op["output"])?;
        for (key, member) in members(&shapes[output]) {
            let column = &shapes[table]["members"][key];
            let uuid = uuid_member(shapes, column);
            if uuid && nullable(column) && !optional_field(&shapes[output], member) {
                return Err(format!(
                    "{output}${key}: nullable UUID column {table}${key} requires an optional insert result field"
                ));
            }
            let infer =
                uuid && !has(&shapes[output], TABLE) && shapes[target(member)?]["type"] == "string";
            if !infer && !compatible_projection(shapes, column, member)? {
                return Err(format!(
                    "{output}${key}: incompatible UUID mapping for {table}"
                ));
            }
        }
        if let Some(previous) = tables.insert(output, table)
            && previous != table
            && members(&shapes[output]).any(|(key, _)| {
                let uuid = |id: &str| uuid_member(shapes, &shapes[id]["members"][key]);
                uuid(table) != uuid(previous)
            })
        {
            return Err(format!(
                "conflicting UUID columns for insert output {output}"
            ));
        }
    }
    Ok(tables)
}

pub(super) fn model(
    v: &View<'_>,
    id: &str,
    direct: bool,
    insert_table: Option<&str>,
) -> Result<Model, String> {
    let shape = v.shape(id);
    let fields = if direct {
        members(shape).collect()
    } else {
        columns(shape)
    };
    let fields = fields
        .into_iter()
        .map(|(key, member)| {
            let optional = optional_field(shape, member);
            if let Some(source) = insert_table {
                let column = &v.shape(source)["members"][key];
                let uuid = uuid_member(&v.model["shapes"], column);
                let declared = uuid_member(&v.model["shapes"], member);
                if uuid && !declared {
                    let suffix = if optional { " | None" } else { "" };
                    return Ok(Field {
                        name: key.into(),
                        ty: format!("{}.UUID{suffix}", uuid_module(v)),
                    });
                }
            }
            field(v, key, member, optional, direct)
        })
        .collect::<Result<_, _>>()?;
    Ok(Model {
        name: name(id).to_owned(),
        fields,
    })
}

fn optional_field(shape: &Value, member: &Value) -> bool {
    if has(shape, TABLE) {
        nullable(member)
    } else {
        shape["type"] != "union" && !required(member)
    }
}

fn nullable(member: &Value) -> bool {
    !required(member) && !has(member, PRIMARY) && !generated(member)
}

pub(super) fn parameter(v: &View<'_>, key: &str, member: &Value) -> Result<Field, String> {
    field(v, key, member, nullable(member), false)
}

fn field(
    v: &View<'_>,
    key: &str,
    member: &Value,
    optional: bool,
    direct: bool,
) -> Result<Field, String> {
    let mut ty = python_type(v, target(member)?, member, direct, &mut Vec::new())?;
    if optional {
        ty.push_str(" | None");
    }
    Ok(Field {
        name: key.to_owned(),
        ty,
    })
}

pub(crate) fn annotation(
    v: &View<'_>,
    id: &str,
    member: &Value,
    optional: bool,
) -> Result<String, String> {
    let mut ty = python_type(v, id, member, false, &mut Vec::new())?;
    if optional {
        ty.push_str(" | None");
    }
    Ok(ty)
}

// Direct service models use Smithy timestamp metadata.
// Query parameters and synthesized rows use SQL types and datetime timestamps.
fn python_type<'a>(
    v: &'a View<'_>,
    id: &'a str,
    member: &Value,
    direct: bool,
    stack: &mut Vec<&'a str>,
) -> Result<String, String> {
    let shape = v.shape(id);
    if id == UNIT {
        return Ok(if direct { "str" } else { "None" }.into());
    }
    if let Some(ty) = uuid_type(v, id, member) {
        if shape["type"] != "string" {
            return Err(format!("@sqlUuid requires a string target, got {id}"));
        }
        return Ok(ty);
    }
    let kind = shape["type"].as_str().unwrap_or("");
    if matches!(kind, "list" | "set" | "map") {
        if stack.contains(&id) {
            return Err(format!("recursive SQL collection {id}"));
        }
        stack.push(id);
        let map = kind == "map";
        let inner = &shape[if map { "value" } else { "member" }];
        let mut ty = python_type(v, target(inner)?, inner, direct, stack)?;
        stack.pop();
        if has(shape, "smithy.api#sparse") {
            ty.push_str(" | None");
        }
        return Ok(if map {
            format!("dict[str, {ty}]")
        } else {
            format!("list[{ty}]")
        });
    }
    if kind == "timestamp" || id == "smithy.api#Timestamp" {
        let format = member["traits"]
            .get("smithy.api#timestampFormat")
            .or_else(|| shape["traits"].get("smithy.api#timestampFormat"))
            .and_then(Value::as_str);
        return match format {
            Some("epoch-seconds") if direct && stack.is_empty() => Ok("float".into()),
            Some("epoch-seconds" | "date-time") | None => Ok("datetime".into()),
            Some(other) => Err(format!("unsupported SQL timestamp format {other} on {id}")),
        };
    }
    if kind.is_empty() {
        return Err(format!("undefined SQL type {id}"));
    }
    Ok(v.strategy.render_type(v.model, id, false))
}
