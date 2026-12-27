//! Validate the projected HTTP contract before any output is planned.
use crate::{model, name};
use serde_json::Value;
use std::collections::BTreeSet;

mod auth;
mod bindings;
mod capabilities;
#[cfg(test)]
mod tests;

const UNIT: &str = "smithy.api#Unit";
const SOCKET: &str = "smithplates.codegen.http#websocket";
const PROBLEM: &str = "smithplates.codegen.http#httpProblem";
const SIGNED: &str = "smithplates.codegen.http#signedBy";
const PAYLOAD: &str = "smithy.api#httpPayload";
const HEADER: &str = "smithy.api#httpHeader";
const QUERY: &str = "smithy.api#httpQuery";
const LABEL: &str = "smithy.api#httpLabel";
const REQUIRED: &str = "smithy.api#required";

fn has(shape: &Value, id: &str) -> bool {
    shape["traits"].get(id).is_some()
}

fn target(reference: &Value) -> &str {
    reference["target"].as_str().unwrap_or(UNIT)
}

fn refs<'a>(shape: &'a Value, key: &str) -> impl Iterator<Item = &'a str> {
    shape[key].as_array().into_iter().flatten().map(target)
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v))
}

/// IR validation covers the whole service. Target capabilities depend on which
/// operations share an output, including when only models or runtime are emitted.
pub fn validate(
    model: &Value,
    service: &str,
    operations: &[String],
    language: &str,
    settings: &Value,
    root: &std::path::Path,
) -> Result<(Vec<String>, bool), String> {
    let shapes = &model["shapes"];
    let api = &shapes[service];
    let invalid = |reason: String| format!("Invalid @httpService '{service}': {reason}");
    if api["version"].as_str().is_none_or(str::is_empty) {
        return Err(format!(
            "@httpService '{service}' requires a non-empty service version"
        ));
    }
    if let Some(format) = api["traits"][model::HTTP].get("serialization")
        && format != "json"
    {
        return Err(invalid(format!(
            "Unsupported @httpService serialization '{}'",
            format.as_str().unwrap_or_default()
        )));
    }
    let auth = auth::Catalog::new(shapes, api).map_err(invalid)?;
    let mut warnings = Vec::new();
    errors(shapes, api, "service").map_err(invalid)?;
    let mut warned = BTreeSet::new();
    for id in refs(api, "errors").filter(|id| warned.insert(*id)) {
        let problem = &shapes[id]["traits"][PROBLEM];
        let kind = problem["type"].as_str().unwrap_or("about:blank");
        if !problem.is_null() && !kind.starts_with("https://") {
            warnings.push(format!(
                "@httpProblem on error structure '{id}' in service '{service}' uses type '{kind}'; prefer an HTTPS URL to human-readable documentation (RFC 9457 recommends a URI reference identifying the problem type)"
            ));
        }
    }
    if operations.is_empty() {
        return Err(format!(
            "@httpService '{service}' must declare at least one HTTP-bound operation"
        ));
    }
    bindings::signatures(model, service, operations)?;
    let resources = bindings::Resources::new(shapes, api);
    let mut checked = Vec::new();
    let mut failures = Vec::new();
    for id in operations {
        match Operation::check(id, shapes, &auth, &resources) {
            Ok(op) => {
                if let Some(warning) = op.request.order_warning(service, name(id)) {
                    warnings.push(warning);
                }
                checked.push(op);
            }
            Err(reason) => failures.push(format!(
                "Invalid HTTP operation '{}' on service '{service}': {reason}",
                name(id)
            )),
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    check_models(model, service, operations)?;
    let protected = capabilities::check(shapes, service, &checked, language, settings, root)
        .map_err(invalid)?;
    Ok((warnings, protected))
}

struct Operation<'a> {
    id: &'a str,
    uri: &'a str,
    websocket: bool,
    auth: auth::Alternatives<'a>,
    request: bindings::Request<'a>,
    response_blob: bool,
    response_headers: bool,
}

impl<'a> Operation<'a> {
    fn check(
        id: &'a str,
        shapes: &'a Value,
        catalog: &auth::Catalog<'a>,
        resources: &bindings::Resources<'a>,
    ) -> Result<Self, String> {
        let op = &shapes[id];
        let http = &op["traits"]["smithy.api#http"];
        if http["method"].as_str().is_none_or(str::is_empty) {
            return Err("@http requires a non-empty method".into());
        }
        let uri = http["uri"]
            .as_str()
            .filter(|u| u.starts_with('/'))
            .ok_or("@http URI must begin with '/'")?;
        if let Some(code) = http.get("code") {
            status(id, code)?;
        }
        let websocket = has(op, SOCKET);
        let input = target(&op["input"]);
        let output = target(&op["output"]);
        if websocket && input == UNIT && output == UNIT {
            return Err("@websocket operations must declare at least an input shape (client-to-server messages) or an output shape (server-to-client messages)".into());
        }
        for (side, shape) in [("input", input), ("output", output)] {
            let kind = &shapes[shape]["type"];
            if shape != UNIT && kind != "structure" && !(websocket && kind == "union") {
                let allowed = if websocket {
                    "a structure, union or Unit"
                } else {
                    "a structure or Unit"
                };
                return Err(format!("{side} shape '{shape}' must be {allowed}"));
            }
        }
        errors(shapes, op, "operation")?;
        let auth = catalog.operation(shapes, op)?;
        resources.check(id, &shapes[input])?;
        let request = bindings::Request::new(shapes, input, uri)?;
        auth.check_bindings(&request)?;
        let response = &shapes[output];
        if !websocket {
            bindings::response(output, response)?;
        }
        let response_blob =
            members(response).any(|(_, m)| has(m, PAYLOAD) && shapes[target(m)]["type"] == "blob");
        let response_headers = !websocket && members(response).any(|(_, m)| has(m, HEADER));
        Ok(Self {
            id,
            uri,
            websocket,
            auth,
            request,
            response_blob,
            response_headers,
        })
    }
}

fn status(id: &str, code: &Value) -> Result<(), String> {
    if !matches!(code.as_u64(), Some(100..=599)) {
        return Err(format!(
            "{id}: HTTP status code {code} is not a valid HTTP status"
        ));
    }
    Ok(())
}

fn errors(shapes: &Value, owner: &Value, scope: &str) -> Result<(), String> {
    for id in refs(owner, "errors") {
        let error = &shapes[id];
        let context = format!("{scope} error shape '{id}'");
        if error["type"] != "structure" {
            return Err(format!("{context} must be a structure"));
        }
        if !matches!(
            error["traits"]["smithy.api#error"].as_str(),
            Some("client" | "server")
        ) {
            return Err(format!("{context} must declare @error"));
        }
        let problem = &error["traits"][PROBLEM];
        let code = match (
            error["traits"].get("smithy.api#httpError"),
            problem.get("code"),
        ) {
            (Some(a), Some(b)) if a != b => {
                return Err(format!(
                    "{context} declares @httpError({a}) and @httpProblem(code: {b}) with different status codes"
                ));
            }
            (Some(code), _) | (_, Some(code)) => code,
            _ => {
                return Err(format!(
                    "{context} must declare @httpError or @httpProblem(code: ...)"
                ));
            }
        };
        status(id, code)?;
        bindings::response(id, error)?;
    }
    Ok(())
}

fn check_models(model: &Value, service: &str, operations: &[String]) -> Result<(), String> {
    let selected = model::Service {
        id: service.into(),
        operations: operations.to_vec(),
    };
    let shapes = &model["shapes"];
    for id in model::reachable(model, &[selected], false)? {
        let shape = &shapes[&id];
        if let Some(problem) = shape["traits"].get(PROBLEM) {
            if !has(shape, "smithy.api#error") {
                return Err(format!("{id}: @httpProblem requires @error"));
            }
            if problem["title"].as_str().is_none_or(str::is_empty) {
                return Err(format!("{id}: @httpProblem requires a non-empty title"));
            }
        }
        if let Some(header) = shape["traits"].get("smithplates.codegen.http#httpStaticHeader") {
            if header["name"].as_str().is_none_or(str::is_empty) {
                return Err(format!("{id}: @httpStaticHeader requires a non-empty name"));
            }
            if !header["value"].is_string() {
                return Err(format!("{id}: @httpStaticHeader requires a value"));
            }
        }
        for (key, member) in members(shape) {
            let format = "smithy.api#timestampFormat";
            let value = member["traits"]
                .get(format)
                .or_else(|| shapes[target(member)]["traits"].get(format));
            if let Some(value) = value
                && !matches!(
                    value.as_str(),
                    Some("date-time" | "epoch-seconds" | "http-date")
                )
                && targets_timestamp(shapes, member)
            {
                return Err(format!(
                    "{id}: input member '{key}' has unsupported @timestampFormat value"
                ));
            }
        }
    }
    Ok(())
}

fn targets_timestamp(shapes: &Value, member: &Value) -> bool {
    let mut seen = BTreeSet::new();
    let mut id = target(member);
    while seen.insert(id) {
        let shape = &shapes[id];
        id = match shape["type"].as_str() {
            Some("timestamp") => return true,
            Some("map") => target(&shape["value"]),
            Some("list" | "set") => target(&shape["member"]),
            _ => return false,
        };
    }
    false
}
