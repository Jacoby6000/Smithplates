use super::{Field, Model};
use crate::{View, name, namespace};
use serde_json::Value;
use std::collections::BTreeSet;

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
            let mut visit = |member: &'a Value, traits: &Value| -> Result<(), String> {
                let ty = target(member)?;
                if namespace(ty) != "smithy.api" && uuid(&shapes[ty], traits) {
                    self.aliases.insert(name(ty).to_owned());
                }
                pending.push(ty);
                Ok(())
            };
            match shape["type"].as_str() {
                Some("structure" | "union") => {
                    if !self.models.insert(id) {
                        continue;
                    }
                    for (_, member) in members(shape) {
                        visit(member, member)?;
                    }
                }
                // Collection annotations and codecs use the target's UUID traits only.
                Some("list" | "set") => visit(&shape["member"], &Value::Null)?,
                Some("map") => visit(&shape["value"], &Value::Null)?,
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
        service: &str,
        operations: &[&str],
    ) -> Result<Self, String> {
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
            slot => slot.insert(Closure::tables(shapes)?).clone(),
        };
        all.walk(shapes, pending)?;
        models.extend(all.models.difference(&direct));
        // The shared table closure can include unions from other services.
        // Their validators need local enum modules even in a filtered output.
        let mut payloads = Closure::default();
        let unions = models
            .iter()
            .copied()
            .filter(|id| shapes[*id]["type"] == "union")
            .collect();
        payloads.walk(shapes, unions)?;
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

fn uuid(shape: &Value, member: &Value) -> bool {
    has(member, UUID) || has(member, AUTO_UUID) || has(shape, UUID)
}

pub(crate) fn member_optional(shape: &Value, member: &Value) -> bool {
    if has(shape, TABLE) {
        nullable(member)
    } else {
        shape["type"] != "union" && !required(member)
    }
}

pub(super) fn model(v: &View<'_>, id: &str, usage: ModelUse) -> Result<Model, String> {
    let shape = v.shape(id);
    let fields = if usage != ModelUse::Row {
        members(shape).collect()
    } else {
        columns(shape)
    };
    let fields = fields
        .into_iter()
        .map(|(key, member)| field(v, key, member, member_optional(shape, member), usage))
        .collect::<Result<_, _>>()?;
    Ok(Model {
        name: name(id).to_owned(),
        fields,
    })
}

fn nullable(member: &Value) -> bool {
    !required(member) && !has(member, PRIMARY) && !generated(member)
}

pub(super) fn parameter(v: &View<'_>, key: &str, member: &Value) -> Result<Field, String> {
    field(v, key, member, nullable(member), ModelUse::Row)
}

fn field(
    v: &View<'_>,
    key: &str,
    member: &Value,
    optional: bool,
    usage: ModelUse,
) -> Result<Field, String> {
    let mut ty = python_type(v, target(member)?, member, usage, &mut Vec::new())?;
    if optional {
        ty.push_str(" | None");
    }
    Ok(Field {
        name: key.to_owned(),
        ty,
    })
}

pub(super) fn output_type(v: &View<'_>, id: &str) -> Result<String, String> {
    python_type(v, id, &Value::Null, ModelUse::Row, &mut Vec::new())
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
    v: &'a View<'_>,
    id: &'a str,
    member: &Value,
    usage: ModelUse,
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
    if namespace(id) != "smithy.api" && uuid(shape, member) {
        return Ok(name(id).to_owned());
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
        let mut ty = python_type(v, target(inner)?, &Value::Null, usage, stack)?;
        stack.pop();
        if [shape, member, inner]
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
