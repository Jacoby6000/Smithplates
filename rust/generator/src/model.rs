//! Index projected shapes without discarding custom traits or changing member order.
use crate::{name, namespace};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const HTTP: &str = "smithplates.codegen.http#httpService";
pub const SQL: &str = "smithplates.codegen.sql#sqlService";
const UNIT: &str = "smithy.api#Unit";

#[derive(Debug)]
pub struct Service {
    pub id: String,
    pub operations: Vec<String>,
}

pub fn normalize(input: &Value) -> Result<Value, String> {
    if input["smithy"] != "2.0" {
        return Err("expected a projected Smithy 2.0 JSON model".into());
    }
    let mut model = input.clone();
    let shapes = model["shapes"]
        .as_object_mut()
        .ok_or("expected a shapes object")?;
    for (id, shape) in shapes.iter_mut() {
        if namespace(id).is_empty() || name(id).is_empty() || !shape["type"].is_string() {
            return Err(format!("invalid projected shape {id}"));
        }
        if shape.get("mixins").is_some() {
            *shape = crate::neutral::effective(input, id)?.into_owned();
        }
        check_traits(id, shape)?;
        if let Some(members) = shape.get("members") {
            for (key, m) in members
                .as_object()
                .ok_or_else(|| format!("{id}: invalid members"))?
            {
                check_traits(&format!("{id}${key}"), m)?;
            }
        }
        if shape["type"] == "operation" {
            for slot in ["input", "output"] {
                if shape.get(slot).is_none() {
                    shape[slot] = json!({"target": UNIT});
                }
            }
        }
    }
    for kind in [
        "boolean",
        "string",
        "byte",
        "short",
        "integer",
        "long",
        "bigInteger",
        "float",
        "double",
        "bigDecimal",
        "timestamp",
        "document",
        "blob",
    ] {
        let mut simple = kind.to_owned();
        simple[..1].make_ascii_uppercase();
        shapes
            .entry(format!("smithy.api#{simple}"))
            .or_insert_with(|| json!({"type":kind}));
        let default = match kind {
            "boolean" => json!(false),
            "byte" | "short" | "integer" | "long" | "float" | "double" => json!(0),
            _ => continue,
        };
        shapes
            .entry(format!("smithy.api#Primitive{simple}"))
            .or_insert_with(|| json!({"type":kind,"traits":{"smithy.api#default":default}}));
    }
    shapes.entry(UNIT).or_insert_with(
        || json!({"type":"structure","members":{},"traits":{"smithy.api#unitType":{}}}),
    );
    Ok(model)
}

fn check_traits(id: &str, shape: &Value) -> Result<(), String> {
    if let Some(traits) = shape.get("traits") {
        for (key, node) in traits
            .as_object()
            .ok_or_else(|| format!("{id}: invalid traits"))?
        {
            if key == crate::ddl::diff::MANUAL && (id.contains('$') || shape["type"] != "structure")
            {
                return Err(format!("{id}: @sqlManualMigration requires a structure"));
            }
            smithplates_traits::validate_trait(key, node).map_err(|e| format!("{id}: {e}"))?;
        }
    }
    Ok(())
}

fn target<'a>(owner: &str, reference: &'a Value) -> Result<&'a str, String> {
    reference["target"]
        .as_str()
        .ok_or_else(|| format!("{owner}: expected a target shape ID"))
}

fn references<'a>(id: &str, shape: &'a Value, key: &str) -> Result<Vec<&'a str>, String> {
    let Some(items) = shape.get(key) else {
        return Ok(Vec::new());
    };
    items
        .as_array()
        .ok_or_else(|| format!("{id}: invalid {key}"))?
        .iter()
        .map(|v| target(id, v))
        .collect()
}

pub fn services(model: &Value, feature: &str) -> Result<Vec<Service>, String> {
    let shapes = &model["shapes"];
    let mut result = Vec::new();
    for (id, shape) in shapes.as_object().ok_or("missing shapes")? {
        if shape["type"] != "service"
            || shape["traits"].get(feature).is_none()
            || shape["traits"].get("smithy.api#mixin").is_some()
        {
            continue;
        }
        let mut pending = vec![id.as_str()];
        let mut visited = BTreeSet::new();
        let mut operations = BTreeSet::new();
        while let Some(owner) = pending.pop() {
            if !visited.insert(owner) {
                continue;
            }
            let node = &shapes[owner];
            if owner != id && node["type"] != "resource" {
                return Err(format!("{id}: unresolved resource {owner}"));
            }
            pending.extend(references(owner, node, "resources")?);
            for key in ["operations", "collectionOperations"] {
                operations.extend(references(owner, node, key)?);
            }
            for key in ["create", "read", "update", "delete", "list", "put"] {
                if let Some(reference) = node.get(key) {
                    operations.insert(target(owner, reference)?);
                }
            }
        }
        for op in &operations {
            let node = &shapes[*op];
            if node["type"] != "operation" {
                return Err(format!("{id}: unresolved operation {op}"));
            }
            if feature == HTTP {
                if !node["traits"]["smithy.api#http"].is_object() {
                    return Err(format!("{op}: operation must declare an @http binding"));
                }
                if tags(node).next().is_none() {
                    return Err(format!(
                        "{op}: operation must declare at least one @tags value for route grouping"
                    ));
                }
            }
        }
        result.push(Service {
            id: id.clone(),
            operations: operations.into_iter().map(str::to_owned).collect(),
        });
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(result)
}

pub fn tags(shape: &Value) -> impl Iterator<Item = &str> {
    shape["traits"]["smithy.api#tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(if shape["type"] == "operation" {
            1
        } else {
            usize::MAX
        })
}

pub fn selector<'a>(entry: &'a Value, key: &str) -> BTreeSet<&'a str> {
    entry[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

pub fn select(model: &Value, available: &[Service], entry: &Value) -> Vec<Service> {
    let wanted = selector(entry, "services");
    let filter = selector(entry, "tags");
    available
        .iter()
        .filter(|s| {
            wanted.is_empty() || wanted.contains(s.id.as_str()) || wanted.contains(name(&s.id))
        })
        .filter_map(|s| {
            let operations: Vec<_> = s
                .operations
                .iter()
                .filter(|op| {
                    filter.is_empty() || tags(&model["shapes"][*op]).any(|tag| filter.contains(tag))
                })
                .cloned()
                .collect();
            (filter.is_empty() || !operations.is_empty()).then(|| Service {
                id: s.id.clone(),
                operations,
            })
        })
        .collect()
}

/// Traverse aliases and collections too, but emit only named models.
pub fn reachable(model: &Value, services: &[Service], sql: bool) -> Result<Vec<String>, String> {
    let shapes = &model["shapes"];
    let mut pending = Vec::new();
    for s in services {
        pending.extend(references(&s.id, &shapes[&s.id], "errors")?);
        for op in &s.operations {
            let node = &shapes[op];
            for key in ["input", "output"] {
                pending.push(target(op, &node[key])?)
            }
            pending.extend(references(op, node, "errors")?);
        }
    }
    if sql {
        for (id, shape) in shapes.as_object().ok_or("missing shapes")? {
            if shape["traits"]
                .get("smithplates.codegen.sql#sqlTable")
                .is_some()
            {
                pending.push(id);
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut emitted = BTreeSet::new();
    let mut aliases = BTreeMap::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) || id == UNIT {
            continue;
        }
        let shape = &shapes[id];
        match shape["type"].as_str() {
            Some("structure" | "union" | "enum" | "intEnum") => {
                if id != "smithplates.codegen.sql#DerivedStruct" {
                    emitted.insert(id.to_owned());
                }
                for m in shape["members"]
                    .as_object()
                    .into_iter()
                    .flat_map(|m| m.values())
                {
                    pending.push(target(id, m)?);
                }
            }
            Some("list" | "set" | "map") => {
                let child = if shape["type"] == "map" {
                    pending.push(target(id, &shape["key"])?);
                    target(id, &shape["value"])?
                } else {
                    target(id, &shape["member"])?
                };
                aliases.insert(id, child);
                pending.push(child);
            }
            Some(
                "string" | "blob" | "document" | "integer" | "short" | "byte" | "long" | "float"
                | "double" | "bigInteger" | "bigDecimal" | "timestamp" | "boolean",
            ) => {}
            Some(kind) => return Err(format!("unexpected {kind} in data model: {id}")),
            None => return Err(format!("unresolved model shape: {id}")),
        }
    }
    while let Some((start, mut next)) = aliases.pop_first() {
        while next != start {
            let Some(child) = aliases.remove(next) else {
                break;
            };
            next = child;
        }
        if next == start {
            return Err(format!("cyclic collection alias: {start}"));
        }
    }
    Ok(emitted.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resource_closure_and_member_traits() {
        let model=normalize(&json!({"smithy":"2.0","shapes":{
            "x#Api":{"type":"service","traits":{(HTTP):{}},"resources":[{"target":"x#Foo"}]},
            "x#Foo":{"type":"resource","read":{"target":"x#Read"},"operations":[{"target":"x#Read"}]},
            "x#Read":{"type":"operation","traits":{"smithy.api#tags":["read"],"smithy.api#http":{}},"output":{"target":"y#Tree"}},
            "y#Tree":{"type":"structure","members":{"items":{"target":"y#List","traits":{"x#extra":[true,42]}}}},
            "y#List":{"type":"list","member":{"target":"y#Tree"}}
        }})).unwrap();
        let services = services(&model, HTTP).unwrap();
        assert_eq!(services[0].operations, ["x#Read"]);
        assert_eq!(reachable(&model, &services, false).unwrap(), ["y#Tree"]);
        assert_eq!(
            model["shapes"]["y#Tree"]["members"]["items"]["traits"]["x#extra"][1],
            42
        );
        assert!(select(&model, &services, &json!({"tags":["write"]})).is_empty());
    }
}
