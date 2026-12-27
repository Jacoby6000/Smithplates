use super::*;
use crate::Strategy;
use std::collections::BTreeMap;

struct Target<'a> {
    framework: &'a str,
    directory: String,
    rest_auth: bool,
    python: bool,
    non_binary: bool,
    tracing: bool,
}

impl<'a> Target<'a> {
    fn new(
        language: &str,
        settings: &'a Value,
        role: &str,
        protected: bool,
        root: &std::path::Path,
    ) -> Result<Self, String> {
        let side = &settings["http"][role];
        let framework = if role == "server" {
            side["webFramework"].as_str().unwrap_or("fastapi")
        } else {
            side["httpLibrary"].as_str().unwrap_or(match language {
                "python" => "httpx",
                "rust" => "reqwest",
                _ => "",
            })
        };
        let directory = side["templateDirectory"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("classpath:{language}/src/http/{role}"));
        let path = directory
            .strip_prefix("classpath:")
            .unwrap_or_default()
            .trim_matches('/');
        let bundled = matches!(
            (path, framework),
            ("python/src/http/server", "fastapi")
                | ("python/src/http/client", "httpx" | "httpx2")
                | ("typescript/src/http/client", "fetch")
                | ("rust/src/http/client", "reqwest")
        );
        let rest_auth = bundled
            && (!protected || !crate::deck::has_overrides(settings, side, framework, root)?);
        let python = rest_auth && matches!(framework, "fastapi" | "httpx" | "httpx2");
        let non_binary = matches!(path, "typescript/src/http/client" | "rust/src/http/client");
        let signal = |key: &str, default: bool| {
            side["openTelemetry"][key]
                .as_bool()
                .or_else(|| settings["openTelemetry"][key].as_bool())
                .unwrap_or(default)
        };
        let tracing = matches!(framework, "httpx" | "httpx2")
            && signal("enabled", false)
            && signal("traces", true);
        Ok(Self {
            framework,
            directory,
            rest_auth,
            python,
            non_binary,
            tracing,
        })
    }

    fn operation(&self, op: &Operation<'_>) -> Result<(), String> {
        let name = name(op.id);
        if op.auth.authenticated() {
            if op.websocket && (!self.python || !op.auth.bearer_only()) {
                return Err(format!(
                    "authenticated WebSocket operation '{name}' is not supported; only bundled Python FastAPI, HTTPX and HTTPX2 targets support bearer authentication on WebSockets"
                ));
            }
            if !op.websocket && !self.rest_auth {
                return Err(format!(
                    "authenticated REST operation '{name}' is not supported by HTTP target '{}' from '{}'",
                    self.framework, self.directory
                ));
            }
        }
        let signed = op.request.signed.is_some();
        let binary = op.request.blob || op.response_blob;
        if signed && !self.python {
            return Err(format!(
                "@signedBy on '{name}' requires bundled Python FastAPI, HTTPX or HTTPX2 without overrides"
            ));
        }
        if self.tracing
            && (signed || binary)
            && ["TraceParent", "TraceState"]
                .into_iter()
                .any(|key| op.request.uses_header(key) || op.auth.uses_header(key))
        {
            return Err(format!(
                "signed or binary operation '{name}' cannot use TraceParent or TraceState headers with client tracing"
            ));
        }
        if self.non_binary && binary {
            return Err(format!(
                "blob HTTP payload on '{name}' is unsupported by '{}'",
                self.framework
            ));
        }
        if (signed || binary) && op.uri.contains('?') {
            return Err(format!(
                "signed or binary operation '{name}' cannot use URI query literals; use @httpQuery"
            ));
        }
        if op.response_blob && op.response_headers {
            return Err(format!(
                "blob response on '{name}' cannot be combined with dynamic response headers"
            ));
        }
        Ok(())
    }
}

pub(super) fn check(
    shapes: &Value,
    service: &str,
    operations: &[Operation<'_>],
    language: &str,
    settings: &Value,
    root: &std::path::Path,
) -> Result<bool, String> {
    let http = &settings["http"];
    let outputs = http["outputs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[Value::Null]);
    let mut groups = Vec::new();
    for entry in outputs {
        let selected = model::selector(entry, "services");
        if !selected.is_empty() && !selected.contains(service) && !selected.contains(name(service))
        {
            continue;
        }
        let tags = model::selector(entry, "tags");
        let group: Vec<_> = operations
            .iter()
            .filter(|op| {
                tags.is_empty() || model::tags(&shapes[op.id]).any(|tag| tags.contains(tag))
            })
            .collect();
        if !group.is_empty() {
            groups.push(group);
        }
    }
    if groups.is_empty() {
        return Ok(false);
    }
    let protected = groups
        .iter()
        .flatten()
        .any(|op| op.auth.authenticated() || op.request.signed.is_some());
    let targets = ["server", "client"]
        .into_iter()
        .filter(|role| http[*role].is_object())
        .map(|role| Target::new(language, settings, role, protected, root))
        .collect::<Result<Vec<_>, _>>()?;
    let python = targets
        .iter()
        .any(|t| t.python)
        .then(|| Strategy::new("python"))
        .transpose()?;
    let client = targets
        .iter()
        .any(|t| t.python && matches!(t.framework, "httpx" | "httpx2"));
    for group in groups {
        let mut aliases: BTreeMap<String, Vec<&Operation<'_>>> = BTreeMap::new();
        for op in group {
            for target in &targets {
                target.operation(op)?;
            }
            if let Some(strategy) = &python {
                let raw = name(op.id);
                let method = strategy.function(raw);
                if method != raw {
                    aliases.entry(method).or_default().push(op);
                }
                aliases.entry(raw.to_owned()).or_default().push(op);
                if !op.websocket {
                    parameters(strategy, shapes, op)?;
                    if client {
                        client_bindings(shapes, service, op)?;
                    }
                }
            }
        }
        for (key, ops) in aliases {
            if ops.windows(2).any(|pair| pair[0].auth != pair[1].auth) {
                let names = ops
                    .iter()
                    .map(|op| name(op.id))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "ambiguous Python auth binding '{key}' for operations {names}"
                ));
            }
        }
    }
    Ok(protected)
}

fn parameters(strategy: &Strategy, shapes: &Value, op: &Operation<'_>) -> Result<(), String> {
    if !op.request.flattened() {
        return Ok(());
    }
    let input = &shapes[op.request.id];
    let mut parameters: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (key, field) in members(input) {
        parameters
            .entry(strategy.member(key))
            .or_default()
            .push(key);
        if op.request.signed == Some(key) {
            let shape = &shapes[target(field)];
            let default = "smithy.api#default";
            if let Some(value) = field["traits"]
                .get(default)
                .or_else(|| shape["traits"].get(default))
                && !value.is_null()
                && !supported_default(shape, value)
            {
                return Err(format!(
                    "Unsupported @default on @signedBy payload '{key}' of type {}",
                    shape["type"]
                ));
            }
        }
    }
    for (param, mut raw) in parameters {
        if raw.len() > 1 {
            raw.sort_unstable();
            return Err(format!(
                "ambiguous Python parameter '{param}' on '{}' for members {}",
                name(op.id),
                raw.join(", ")
            ));
        }
    }
    Ok(())
}

fn supported_default(shape: &Value, value: &Value) -> bool {
    match shape["type"].as_str() {
        Some("string") => value.is_string(),
        Some("boolean") => value.is_boolean(),
        Some(
            "byte" | "short" | "integer" | "long" | "bigInteger" | "float" | "double"
            | "bigDecimal",
        ) => value.is_number(),
        Some("list" | "set") => value.as_array().is_some_and(Vec::is_empty),
        Some("map") => value.as_object().is_some_and(serde_json::Map::is_empty),
        Some("enum" | "intEnum") => members(shape).any(|(key, member)| {
            let literal = &member["traits"]["smithy.api#enumValue"];
            literal == value || (literal.is_null() && value == key)
        }),
        _ => false,
    }
}

fn client_bindings(shapes: &Value, service: &str, op: &Operation<'_>) -> Result<(), String> {
    let input = &shapes[op.request.id];
    for (key, field) in members(input) {
        if let Some(filename) = field["traits"]["smithplates.codegen.http#multipartFile"].as_str() {
            if !op.request.blob
                || !has(field, PAYLOAD)
                || !has(field, REQUIRED)
                || has(field, SIGNED)
                || has(&shapes[target(field)], "smithy.api#streaming")
            {
                return Err(format!(
                    "{}${key}: @multipartFile requires a non-streaming blob payload",
                    op.request.id
                ));
            }
            let sibling = &input["members"][filename];
            if !has(sibling, REQUIRED)
                || bindings::body(sibling)
                || shapes[target(sibling)]["type"] != "string"
            {
                return Err(format!(
                    "{}: @multipartFile requires a required string route member '{filename}'",
                    op.id
                ));
            }
        }
    }
    let operation = &shapes[op.id];
    let output = target(&operation["output"]);
    let success = if op.response_blob {
        None
    } else if !op.response_headers {
        Some(
            members(&shapes[output])
                .find(|(_, m)| has(m, PAYLOAD))
                .map_or(output, |(_, m)| target(m)),
        )
    } else {
        Some(output)
    };
    for id in success
        .into_iter()
        .chain(refs(operation, "errors"))
        .chain(refs(&shapes[service], "errors"))
    {
        let body = members(&shapes[id])
            .filter(|(_, field)| !has(field, HEADER))
            .collect::<Vec<_>>();
        if body.len() > 1
            && body.iter().any(|(_, field)| {
                has(field, "smithplates.codegen.http#jsonRoot") || has(field, PAYLOAD)
            })
        {
            return Err(format!(
                "{}: a JSON root must be the only response body member",
                op.id
            ));
        }
    }
    Ok(())
}
