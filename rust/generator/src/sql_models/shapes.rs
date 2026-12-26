use super::{Field, Model};
use crate::{View, name, namespace};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) const UNIT: &str = "smithy.api#Unit";
pub(super) const DERIVED: &str = "smithplates.codegen.sql#DerivedStruct";

pub(super) fn sql<'a>(shape: &'a Value, key: &str) -> &'a Value {
    &shape["traits"][format!("smithplates.codegen.sql#sql{key}")]
}

pub(super) fn has(shape: &Value, key: &str) -> bool {
    !sql(shape, key).is_null()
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
    has(member, "CreatedTimestamp") || has(member, "UpdatedTimestamp")
}

pub(super) fn generated(member: &Value) -> bool {
    has(member, "AutoUuid") || has(member, "AutoIncrement") || managed_timestamp(member)
}

pub(super) fn columns(shape: &Value) -> Vec<(&str, &Value)> {
    let mut columns: Vec<_> = members(shape).collect();
    if has(shape, "Table") {
        // Unindexed members come first in declaration order.
        columns.sort_by_key(|(_, m)| {
            sql(m, "ColumnIndex")["index"].as_i64().or_else(|| {
                if has(m, "UpdatedTimestamp") {
                    Some(i64::from(i32::MAX))
                } else if has(m, "CreatedTimestamp") {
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

impl<'a> Shapes<'a> {
    pub fn collect(v: &'a View<'_>, operations: &[&str]) -> Result<Self, String> {
        let mut models = Vec::new();
        let mut direct = BTreeSet::new();
        let mut pending = Vec::new();
        let mut aliases = BTreeSet::new();
        let mut enums = BTreeSet::new();

        // Operation-bound structures and errors precede the sorted table closure.
        for &id in operations {
            let op = v.shape(id);
            for reference in [op.get("input"), op.get("output")]
                .into_iter()
                .flatten()
                .chain(op["errors"].as_array().into_iter().flatten())
            {
                let id = target(reference)?;
                if matches!(id, UNIT | DERIVED) {
                    continue;
                }
                if matches!(v.shape(id)["type"].as_str(), Some("structure" | "union"))
                    && direct.insert(id)
                {
                    models.push(id);
                }
                pending.push(id);
            }
        }
        for (id, shape) in v.model["shapes"].as_object().into_iter().flatten() {
            if shape["type"] == "structure" && has(shape, "Table") {
                pending.push(id.as_str());
                for (_, member) in members(shape) {
                    let ty = target(member)?;
                    if uuid(v, member, ty) && namespace(ty) != "smithy.api" {
                        aliases.insert(name(ty).to_owned());
                    }
                }
            }
        }
        let mut visited = BTreeSet::new();
        let mut extra = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) || matches!(id, UNIT | DERIVED) {
                continue;
            }
            let shape = v.shape(id);
            match shape["type"].as_str() {
                Some("structure" | "union") => {
                    if !direct.contains(id) {
                        extra.insert(id);
                    }
                    for (_, member) in members(shape) {
                        pending.push(target(member)?);
                    }
                }
                Some("list" | "set") => pending.push(target(&shape["member"])?),
                Some("map") => pending.push(target(&shape["value"])?),
                Some("enum" | "intEnum") if namespace(id) == namespace(v.service) => {
                    enums.insert(id);
                }
                None if namespace(id) != "smithy.api" => {
                    return Err(format!("undefined SQL shape {id}"));
                }
                _ => {}
            }
        }
        models.extend(extra);
        Ok(Self {
            models,
            direct,
            aliases,
            enums,
        })
    }
}

fn uuid(v: &View<'_>, member: &Value, id: &str) -> bool {
    has(member, "Uuid") || has(member, "AutoUuid") || has(v.shape(id), "Uuid")
}

pub(super) fn model(v: &View<'_>, id: &str, direct: bool) -> Result<Model, String> {
    let shape = v.shape(id);
    let table = has(shape, "Table");
    let union = shape["type"] == "union";
    let fields = if direct {
        members(shape).collect()
    } else {
        columns(shape)
    };
    let fields = fields
        .into_iter()
        .map(|(key, member)| {
            let optional = !union
                && if table {
                    nullable(member)
                } else {
                    !required(member)
                };
            field(v, key, member, optional, direct)
        })
        .collect::<Result<_, _>>()?;
    Ok(Model {
        name: name(id).to_owned(),
        fields,
    })
}

fn nullable(member: &Value) -> bool {
    !required(member) && !has(member, "PrimaryKey") && !generated(member)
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

pub(super) fn output_type(v: &View<'_>, id: &str) -> Result<String, String> {
    python_type(v, id, &Value::Null, false, &mut Vec::new())
}

// Direct service models use Smithy timestamp and sparse collection metadata.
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
    if uuid(v, member, id) && namespace(id) != "smithy.api" {
        return Ok(name(id).to_owned());
    }
    let kind = shape["type"].as_str().unwrap_or("");
    if matches!(kind, "list" | "set" | "map") {
        if stack.contains(&id) {
            return Err(format!("recursive SQL collection {id}"));
        }
        stack.push(id);
        let map = kind == "map";
        let inner = &shape[if map { "value" } else { "member" }];
        let mut ty = python_type(v, target(inner)?, &Value::Null, direct, stack)?;
        stack.pop();
        if direct
            && !map
            && [shape, member, inner]
                .iter()
                .any(|s| s["traits"].get("smithy.api#sparse").is_some())
        {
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
