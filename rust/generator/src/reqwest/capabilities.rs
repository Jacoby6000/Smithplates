use super::{PROBLEM, UNIT, errors, has, members, target, wire};
use crate::{View, model, name};
use serde_json::Value;
use std::collections::HashSet;

const UNSUPPORTED: &[&str] = &[
    "httpQueryParams",
    "httpPrefixHeaders",
    "httpResponseCode",
    "streaming",
    "sparse",
    "default",
    "timestampFormat",
    "mediaType",
    "length",
    "range",
    "pattern",
    "uniqueItems",
    "httpChecksumRequired",
    "enum",
];

pub(super) fn validate(v: &View<'_>) -> Result<(), String> {
    let client = &v.settings["http"]["client"];
    if client["mode"].as_str().is_some_and(|mode| mode != "async")
        || client["httpLibrary"]
            .as_str()
            .is_some_and(|lib| lib != "reqwest")
        || (v.role == "client" && v.variant != "reqwest")
    {
        return Err("only async reqwest is supported".into());
    }
    let available = model::services(v.model, model::HTTP)?;
    let selected = model::select(v.model, &available, v.output);
    if !matches!(selected.as_slice(), [service] if service.id == v.service) {
        return Err("select exactly one service per HTTP output entry; use separate output directories for multiple services".into());
    }
    let service = v.shape(v.service);
    if service["traits"][model::HTTP]["serialization"]
        .as_str()
        .is_some_and(|value| value != "json")
    {
        return Err("non-JSON media types are unsupported".into());
    }
    validate_graph(v)?;
    if v.models.is_empty() {
        return Err("at least one input/output model is required".into());
    }
    if v.operations.is_empty() {
        return Err(format!(
            "{}: service must declare at least one operation",
            v.service
        ));
    }
    let mut names = HashSet::new();
    for id in v.models {
        let class = v.strategy.class(name(id));
        if matches!(
            class.as_str(),
            "HttpProblem" | "String" | "Vec" | "Option" | "Result" | "Self_"
        ) {
            return Err(format!("reserved model name '{class}'; rename the shape"));
        }
        if !names.insert(class.clone()) {
            return Err(format!(
                "duplicate flat model name '{class}'; rename the shapes"
            ));
        }
        validate_members(v, id)?;
    }
    Ok(())
}

fn check_traits(id: &str, shape: &Value) -> Result<(), String> {
    for (key, _) in shape["traits"].as_object().into_iter().flatten() {
        if key
            .strip_prefix("smithy.api#")
            .is_some_and(|t| UNSUPPORTED.contains(&t))
        {
            return Err(format!(
                "{id}: unsupported @{key}; remove it or use another target"
            ));
        }
    }
    if has(shape, "smithplates.codegen.http#signedBy") {
        return Err(format!("{id}: @signedBy is unsupported by reqwest"));
    }
    if has(shape, "smithy.api#httpPayload") && !has(shape, "smithy.api#nestedProperties") {
        return Err(format!(
            "{id}: raw @httpPayload is unsupported; use @nestedProperties JSON structures"
        ));
    }
    Ok(())
}

// Walk the original references before rendering types. Collections may themselves
// be recursive, and aliases and resource members need the same trait checks.
fn validate_graph(v: &View<'_>) -> Result<(), String> {
    let mut stack: Vec<_> = v
        .models
        .iter()
        .chain(v.operations)
        .map(|id| (id.as_str(), false))
        .collect();
    stack.push((v.service, false));
    let mut active = HashSet::new();
    let mut complete = HashSet::new();
    while let Some((id, leaving)) = stack.pop() {
        if leaving {
            active.remove(id);
            complete.insert(id);
            continue;
        }
        if id == UNIT || complete.contains(id) {
            continue;
        }
        if !active.insert(id) {
            return Err(format!(
                "{id}: recursive models are unsupported; remove the recursive edge"
            ));
        }
        stack.push((id, true));
        let shape = v.shape(id);
        check_traits(id, shape)?;
        match shape["type"].as_str() {
            Some(
                "boolean" | "string" | "integer" | "long" | "document" | "enum" | "structure"
                | "union" | "list",
            ) => {}
            Some("map") => {
                if v.shape(target(&shape["key"])?)["type"] != "string" {
                    return Err(format!("{id}: only string-keyed maps are supported"));
                }
            }
            Some("service" | "operation" | "resource") => {
                for key in [
                    "input", "output", "create", "put", "read", "update", "delete", "list",
                ] {
                    if let Some(reference) = shape.get(key) {
                        stack.push((target(reference)?, false));
                    }
                }
                for key in ["resources", "operations", "collectionOperations", "errors"] {
                    for reference in shape[key].as_array().into_iter().flatten() {
                        stack.push((target(reference)?, false));
                    }
                }
                for key in ["identifiers", "properties"] {
                    for (_, reference) in shape[key].as_object().into_iter().flatten() {
                        stack.push((target(reference)?, false));
                    }
                }
                // Report payload wrappers consistently for success and both error scopes.
                for reference in shape.get("output").into_iter().chain(errors(shape)) {
                    let response = target(reference)?;
                    if members(v.shape(response)).any(|(_, m)| has(m, "smithy.api#httpPayload")) {
                        return Err(format!(
                            "{response}: response payload wrappers are unsupported; use a JSON output structure"
                        ));
                    }
                }
            }
            Some(kind) => {
                return Err(format!(
                    "{id}: unsupported {kind}; use supported JSON types"
                ));
            }
            None => return Err(format!("undefined shape '{id}'")),
        }
        let collection = ["member", "key", "value"]
            .into_iter()
            .filter_map(|k| shape.get(k).map(|m| (k, m)));
        for (key, member) in members(shape).chain(collection) {
            check_traits(&format!("{id}${key}"), member)?;
            stack.push((target(member)?, false));
        }
    }
    Ok(())
}

fn validate_members(v: &View<'_>, id: &str) -> Result<(), String> {
    let shape = v.shape(id);
    let mut fields = HashSet::new();
    let mut variants = HashSet::new();
    let mut wires = HashSet::new();
    let shared = [
        "type",
        "title",
        "status",
        "detail",
        "instance",
        "http_problem",
    ];
    for (key, member) in members(shape) {
        let field = v.strategy.member(key);
        let wire = wire(key, member);
        if shape["type"] != "enum" && !fields.insert(field.clone()) {
            return Err(format!("{id}: duplicate Rust member '{field}'"));
        }
        if shape["type"] != "structure" {
            let variant = v.strategy.class(key);
            if variant == "Self_" || !variants.insert(variant.clone()) {
                return Err(format!(
                    "{id}: colliding or reserved Rust variant '{variant}'"
                ));
            }
        }
        if has(shape, PROBLEM)
            && (shared.contains(&key) || shared.contains(&wire) || field == "http_problem")
        {
            return Err(format!(
                "{id}: @httpProblem field '{key}' conflicts with the shared problem model; use its generated http_problem field"
            ));
        }
        if !wires.insert(wire) {
            return Err(format!("{id}: duplicate JSON wire name '{wire}'"));
        }
    }
    Ok(())
}
