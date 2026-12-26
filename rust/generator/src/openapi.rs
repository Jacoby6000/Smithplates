//! Prepare a projected Smithy JSON AST for the Java Smithy OpenAPI plugin.

use serde_json::{Value, json};

const HTTP_SERVICE: &str = "smithplates.codegen.http#httpService";
const HTTP_PROBLEM: &str = "smithplates.codegen.http#httpProblem";
const HTTP_ERROR: &str = "smithy.api#httpError";
const REST_JSON: &str = "aws.protocols#restJson1";

/// Transform a copy of the model. Project mixins to effective traits before calling.
/// Service selection and protocol options belong to the downstream OpenAPI plugin.
pub fn transform(model: &Value, settings: &Value) -> Result<Value, String> {
    if !settings.is_object() {
        return Err("OpenAPI settings must be an object".into());
    }
    let mut staged = model.clone();
    let shapes = staged
        .get_mut("shapes")
        .and_then(Value::as_object_mut)
        .ok_or("expected a Smithy model with a shapes object")?;
    for (id, shape) in shapes.iter_mut() {
        let kind = model["shapes"][id]
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{id}: expected a shape type"))?;
        project_traits(id, shape, kind)?;
        if let Some(members) = shape.get_mut("members") {
            for (name, member) in members
                .as_object_mut()
                .ok_or_else(|| format!("{id}: expected a members object"))?
            {
                project_traits(&format!("{id}${name}"), member, "member")?;
            }
        }
        for name in ["member", "key", "value"] {
            if let Some(member) = shape.get_mut(name) {
                project_traits(&format!("{id}${name}"), member, "member")?;
            }
        }
    }
    shapes.retain(|_, shape| shape["type"] != "apply" || shape.get("traits").is_some());
    Ok(staged)
}

fn project_traits(id: &str, node: &mut Value, kind: &str) -> Result<(), String> {
    let node = node
        .as_object_mut()
        .ok_or_else(|| format!("{id}: expected a shape object"))?;
    let Some(traits) = node.get_mut("traits") else {
        return Ok(());
    };
    let traits = traits
        .as_object_mut()
        .ok_or_else(|| format!("{id}: expected a traits object"))?;
    if traits.is_empty() {
        return Ok(());
    }
    if kind == "structure"
        && !traits.contains_key(HTTP_ERROR)
        && let Some(problem) = traits.get(HTTP_PROBLEM)
    {
        let problem = problem
            .as_object()
            .ok_or_else(|| format!("{id}: expected an @httpProblem object"))?;
        if let Some(code) = problem.get("code") {
            let code = code
                .as_i64()
                .and_then(|code| i32::try_from(code).ok())
                .ok_or_else(|| format!("{id}: @httpProblem.code must be an Integer"))?;
            traits.insert(HTTP_ERROR.into(), code.into());
        }
    }
    if kind == "service" && traits.contains_key(HTTP_SERVICE) {
        traits.entry(REST_JSON).or_insert_with(|| json!({}));
    }
    traits.retain(|name, _| {
        !matches!(
            name.as_str(),
            HTTP_SERVICE
                | HTTP_PROBLEM
                | "smithplates.codegen.http#signedBy"
                | "smithplates.codegen.http#httpStaticHeader"
                | "smithplates.codegen.http#modelPolicy"
                | "smithplates.codegen.http#explicitNull"
                | "smithplates.codegen.http#optionalRouteGroups"
                | "smithplates.codegen.http#nativeResponses"
                | "smithplates.codegen.http#multipartFile"
                | "smithplates.codegen.http#jsonRoot"
                | "smithplates.codegen.http#emptySuccess"
                | "smithplates.codegen.http#omitUnset"
        )
    });
    if traits.is_empty() {
        node.shift_remove("traits");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
