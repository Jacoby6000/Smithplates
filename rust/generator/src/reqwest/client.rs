use super::auth::{Auth, Scheme};
use super::{PROBLEM, Rust, UNIT, errors, has, members, target, wire};
use crate::{View, name};
use askama::Template;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Template)]
#[template(path = "reqwest/client.rs.askama", escape = "none")]
pub(super) struct Client<'a> {
    rust: Rust,
    service: &'a str,
    version: &'a str,
    operations: Vec<Operation<'a>>,
}

impl Client<'_> {
    pub(super) fn uses_auth(&self) -> bool {
        self.operations.iter().any(|op| !op.auth.is_empty())
    }
}

struct Operation<'a> {
    id: &'a str,
    method: String,
    error: String,
    verb: &'a str,
    path: &'a str,
    input: Option<String>,
    request: Request<'a>,
    auth: Vec<Scheme<'a>>,
    requires_auth: bool,
    success: Response<'a>,
    errors: Vec<Response<'a>>,
}

struct Request<'a> {
    bindings: Vec<Binding<'a>>,
    static_headers: Vec<(&'a str, &'a str)>,
    document: bool,
    nested: Option<Nested<'a>>,
}

struct Nested<'a> {
    key: &'a str,
    required: bool,
}

struct Binding<'a> {
    kind: &'a str,
    key: &'a str,
    name: &'a str,
}

struct Response<'a> {
    status: u64,
    model: String,
    headers: Vec<Binding<'a>>,
    static_headers: Vec<(&'a str, &'a str)>,
    allow_empty: bool,
}

crate::expose!(Client<'_> { rust, service, version, operations });
crate::expose!(Operation<'_> {
    id, method, error, verb, path, input, request, auth, requires_auth, success, errors
});
crate::expose!(Request<'_> { bindings, static_headers, document, nested });
crate::expose!(Nested<'_> { key, required });
crate::expose!(Binding<'_> { kind, key, name });
crate::expose!(Response<'_> { status, model, headers, static_headers, allow_empty });

pub(super) fn build<'a>(v: &'a View<'_>) -> Result<Client<'a>, String> {
    let service = v.shape(v.service);
    let version = service["version"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing HTTP service version")?;
    let auth = Auth::service(v)?;
    let mut methods = HashSet::new();
    let mut error_names = HashSet::new();
    let mut operations = Vec::new();
    for id in v.operations {
        let method = v.strategy.function(name(id));
        let class = v.strategy.class(name(id));
        let error = if class == "Transport" {
            "TransportOperationError".into()
        } else {
            format!("{class}Error")
        };
        if !error_names.insert(error.clone()) {
            return Err(format!(
                "duplicate operation error name '{error}'; rename the operations"
            ));
        }
        if !methods.insert(method.clone()) {
            return Err(format!("duplicate operation method '{method}'"));
        }
        if matches!(method.as_str(), "new" | "execute") {
            return Err(format!("reserved operation name '{method}'"));
        }

        let op = v.shape(id);
        let http = &op["traits"]["smithy.api#http"];
        let verb = http["method"]
            .as_str()
            .ok_or_else(|| format!("{id}: operation must declare an @http binding"))?;
        let path = http["uri"]
            .as_str()
            .ok_or_else(|| format!("{id}: missing @http URI"))?;
        if has(op, "smithplates.codegen.http#websocket")
            || path.contains("+}")
            || path.contains(['?', '%'])
        {
            return Err(format!(
                "{id}: WebSockets, greedy labels, URI queries/percent escapes and non-JSON media types are unsupported"
            ));
        }
        if op["traits"]["smithy.api#tags"][0]
            .as_str()
            .is_none_or(str::is_empty)
        {
            return Err(format!(
                "{id}: operation must declare at least one @tags value for route grouping"
            ));
        }
        let input = op.get("input").map(target).transpose()?.unwrap_or(UNIT);
        let output = op.get("output").map(target).transpose()?.unwrap_or(UNIT);
        let schemes = auth
            .operation(op, v.shape(input))
            .map_err(|e| format!("{id}: {e}"))?;
        let status = http
            .get("code")
            .map_or(Ok(200), |code| status_code(id, code))?;
        let success = response(v, output, status, true)?;
        let mut statuses = HashSet::from([status]);
        let mut seen = HashSet::new();
        let mut variants = Vec::new();
        for reference in errors(op).chain(errors(service)) {
            let error_id = target(reference)?;
            if seen.insert(error_id) {
                let code = error_code(error_id, v.shape(error_id))?;
                if !statuses.insert(code) {
                    return Err(format!(
                        "{id}: response statuses must uniquely identify a response model (HTTP {code})"
                    ));
                }
                variants.push(response(v, error_id, code, false)?);
            }
        }
        operations.push(Operation {
            id,
            method,
            error,
            verb,
            path,
            input: (input != UNIT).then(|| v.strategy.class(name(input))),
            request: request(v, input, path)?,
            requires_auth: !schemes.is_empty() && !has(op, "smithy.api#optionalAuth"),
            auth: schemes,
            success,
            errors: variants,
        });
    }
    Ok(Client {
        rust: Rust,
        service: v.service,
        version,
        operations,
    })
}

fn static_headers(shape: &Value) -> Result<Vec<(&str, &str)>, String> {
    let mut headers = Vec::new();
    if let Some(header) = shape["traits"].get("smithplates.codegen.http#httpStaticHeader") {
        let name = header["name"]
            .as_str()
            .ok_or("missing @httpStaticHeader name")?;
        let value = header["value"]
            .as_str()
            .ok_or("missing @httpStaticHeader value")?;
        headers.push((name, value));
    }
    if has(shape, PROBLEM) && !headers.iter().any(|(k, _)| *k == "Content-Type") {
        headers.push(("Content-Type", "application/problem+json"));
        headers.sort_by_key(|(name, _)| *name);
    }
    Ok(headers)
}

fn scalar(shape: &Value) -> Option<&str> {
    shape["type"]
        .as_str()
        .filter(|kind| matches!(*kind, "string" | "boolean" | "integer" | "long"))
}

fn request<'a>(v: &'a View<'_>, id: &str, path: &str) -> Result<Request<'a>, String> {
    let input = v.shape(id);
    if id != UNIT && input["type"] != "structure" {
        return Err(format!("{id}: input shape must be a structure or Unit"));
    }
    let mut bindings = Vec::new();
    let mut document = false;
    let mut nested = None;
    for (key, member) in members(input) {
        let shape = v.shape(target(member)?);
        let traits = &member["traits"];
        let (kind, name) = if has(member, "smithy.api#httpLabel") {
            ("Label", key)
        } else if let Some(query) = traits["smithy.api#httpQuery"].as_str() {
            ("Query", query)
        } else if let Some(header) = traits["smithy.api#httpHeader"].as_str() {
            ("Header", header)
        } else {
            let payload = has(member, "smithy.api#httpPayload");
            let single_nested =
                has(member, "smithy.api#nestedProperties") && members(input).count() == 1;
            if payload || single_nested {
                if nested.is_some() || shape["type"] != "structure" {
                    return Err(format!(
                        "{id}.{key}: expected one @nestedProperties JSON structure"
                    ));
                }
                nested = Some(Nested {
                    key: wire(key, member),
                    required: !payload || has(member, "smithy.api#required"),
                });
            } else {
                document = true;
            }
            continue;
        };
        let repeated = kind == "Query"
            && shape["type"] == "list"
            && scalar(v.shape(target(&shape["member"])?)).is_some();
        if scalar(shape).is_none() && !repeated {
            return Err(format!(
                "{id}.{key}: only scalar labels/headers and scalar or repeated scalar queries are supported"
            ));
        }
        bindings.push(Binding {
            kind,
            key: wire(key, member),
            name: if name.is_empty() { key } else { name },
        });
    }
    if nested.is_some() && document {
        return Err(format!(
            "{id}: @httpPayload cannot be combined with other document members"
        ));
    }
    bindings.sort_by_key(|b| match b.kind {
        "Header" => (0, 0),
        "Label" => (
            1,
            path.find(&format!("{{{}}}", b.name)).unwrap_or(usize::MAX),
        ),
        _ => (2, 0),
    });
    Ok(Request {
        bindings,
        document,
        nested,
        static_headers: static_headers(input)?,
    })
}

fn status_code(id: &str, code: &Value) -> Result<u64, String> {
    code.as_u64()
        .filter(|n| (100..=599).contains(n))
        .ok_or_else(|| format!("{id}: invalid HTTP status code {code}"))
}

fn error_code(id: &str, shape: &Value) -> Result<u64, String> {
    if !has(shape, "smithy.api#error") {
        return Err(format!("{id}: error shape must declare @error"));
    }
    let http = shape["traits"].get("smithy.api#httpError");
    let problem = shape["traits"][PROBLEM].get("code");
    if http.is_some() && problem.is_some() && http != problem {
        return Err(format!(
            "{id}: @httpError and @httpProblem declare different status codes"
        ));
    }
    let code = http.or(problem).ok_or_else(|| {
        format!("{id}: error shape must declare @httpError or @httpProblem(code: ...)")
    })?;
    status_code(id, code)
}

fn response<'a>(
    v: &'a View<'_>,
    id: &str,
    status: u64,
    success: bool,
) -> Result<Response<'a>, String> {
    let shape = v.shape(id);
    if id != UNIT && shape["type"] != "structure" {
        return Err(format!("{id}: response shape must be a structure or Unit"));
    }
    let model = if id == UNIT {
        String::new()
    } else {
        v.strategy.class(name(id))
    };
    if model == "Client" {
        return Err(format!(
            "{id}: error model conflicts with the reserved Client error variant"
        ));
    }
    let mut headers = Vec::new();
    let mut allow_empty = success;
    for (key, member) in members(shape) {
        if let Some(header) = member["traits"]["smithy.api#httpHeader"].as_str() {
            let kind = scalar(v.shape(target(member)?)).ok_or_else(|| {
                format!("{id}.{key}: response headers must be string, boolean, integer or long")
            })?;
            headers.push(Binding {
                key: wire(key, member),
                name: if header.is_empty() { key } else { header },
                kind,
            });
        } else {
            allow_empty = false;
        }
    }
    Ok(Response {
        status,
        model,
        headers,
        static_headers: static_headers(shape)?,
        allow_empty,
    })
}
