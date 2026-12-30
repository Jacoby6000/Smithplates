//! Python FastAPI service, REST route group and WebSocket templates.
use crate::{View, external::Programs, name, namespace, planner::OperationCache};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

mod operation;
mod routes;
#[cfg(test)]
mod tests;
mod validation;
mod websocket;
use operation::*;
use validation::*;

type Names = BTreeSet<String>;

fn target(field: &Value) -> &str {
    field["target"].as_str().unwrap_or("smithy.api#Unit")
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v))
}

fn has(shape: &Value, id: &str) -> bool {
    !shape["traits"][id].is_null()
}

fn literal(value: &str) -> String {
    Value::String(value.replace("\r\n", "\n").replace('\r', "\n")).to_string()
}

fn docstring(value: &str) -> String {
    if value.contains("\"\"\"") || value.ends_with('"') || value.contains(['\\', '\0']) {
        literal(value)
    } else {
        format!("\"\"\"{value}\"\"\"")
    }
}

fn boolean(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| format!("{}{}", c.to_uppercase(), chars.as_str()))
        .unwrap_or_default()
}

fn root(v: &View<'_>) -> String {
    v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}."))
        .collect()
}

fn module(v: &View<'_>, id: &str) -> String {
    let package = v.settings["http"]["modelsPackageName"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}{}", root(v), v.strategy.package(namespace(id))));
    let file = v.strategy.file(name(id));
    format!("{package}.{}", file.trim_end_matches(".py"))
}

struct Group {
    module: String,
    router: String,
    protocol: String,
}

crate::expose!(Group {
    module,
    router,
    protocol
});

impl Group {
    fn new(v: &View<'_>, tag: &str) -> Self {
        let prefix: String = tag.split(['-', '_']).map(capitalize).collect();
        Self {
            module: format!("{}_api", v.strategy.member(tag)),
            router: format!("{prefix}ApiRouter"),
            protocol: format!("{prefix}ApiServiceProtocol"),
        }
    }
}

struct ServiceError<'a> {
    id: &'a str,
    name: &'a str,
    class: String,
    module: String,
    member: String,
    status: u64,
    problem: bool,
    kind: String,
    title: String,
    detail: String,
}

crate::expose!(ServiceError<'_> { name, class, module, member, status, problem, kind, title, detail });

fn errors<'a>(v: &View<'_>, shape: &'a Value) -> Result<Vec<ServiceError<'a>>, String> {
    shape["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reference| {
            let id = target(reference);
            let traits = &v.shape(id)["traits"];
            let problem = &traits["smithplates.codegen.http#httpProblem"];
            let http = traits["smithy.api#httpError"].as_u64();
            let code = problem["code"].as_u64();
            if http.is_some() && code.is_some() && http != code {
                return Err(format!(
                    "{id}: conflicting @httpError and @httpProblem status codes"
                ));
            }
            let status = http
                .or(code)
                .ok_or_else(|| format!("{id}: missing @httpError or @httpProblem code"))?;
            let prop = |key: &str| {
                problem[key]
                    .as_str()
                    .map(literal)
                    .unwrap_or_else(|| "None".into())
            };
            Ok(ServiceError {
                id,
                name: name(id),
                class: v.strategy.class(name(id)),
                module: module(v, id),
                member: v.strategy.member(name(id)),
                status,
                problem: !problem.is_null(),
                kind: prop("type"),
                title: prop("title"),
                detail: prop("detail"),
            })
        })
        .collect()
}

struct Telemetry {
    enabled: bool,
    traces: bool,
    flags: String,
}

crate::expose!(Telemetry {
    enabled,
    traces,
    flags
});

impl Telemetry {
    fn new(settings: &Value) -> Self {
        let http = &settings["http"];
        let signal = |key: &str, default| {
            [&http["server"], http, settings]
                .iter()
                .find_map(|settings| settings["openTelemetry"][key].as_bool())
                .unwrap_or(default)
        };
        let enabled = signal("enabled", false);
        let traces = enabled && signal("traces", true);
        let metrics = enabled && signal("metrics", true);
        Self {
            enabled: traces || metrics,
            traces,
            flags: format!("traces={}, metrics={}", boolean(traces), boolean(metrics)),
        }
    }
}

struct Service<'a> {
    name: &'a str,
    package: String,
    runtime: String,
    problem_module: String,
    title: String,
    description: String,
    version: String,
    errors: Vec<ServiceError<'a>>,
    groups: Vec<Group>,
    auth: bool,
    optional: bool,
    native: bool,
    signed: bool,
    signed_json: bool,
    buffered: bool,
    blobs: bool,
    problems: bool,
    otel: Telemetry,
}

crate::expose!(Service<'_> {
    name, package, runtime, problem_module, title, description, version, errors, groups,
    auth, optional, native, signed, signed_json, buffered, blobs, problems, otel,
});

impl<'a> Service<'a> {
    fn new(v: &'a View<'_>, ops: &[Rc<Operation<'_>>], otel: Telemetry) -> Result<Self, String> {
        let service = v.shape(v.service);
        let traits = &service["traits"];
        let id = name(v.service);
        let runtime = format!("{}smithplates.codegen", root(v));
        // Serialized Smithy sets lose declaration order. Keep registrations in
        // HTTP status order, preserving projection order within each status.
        let mut errors = errors(v, service)?;
        errors.sort_by_key(|error| error.status);
        let signed = ops.iter().any(|op| op.signature.is_some());
        let groups = ops
            .iter()
            .map(|op| op.tag)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|tag| Group::new(v, tag))
            .collect();
        Ok(Self {
            name: id,
            package: format!("{}.{}", v.package, v.strategy.member(id)),
            problem_module: format!("{runtime}.http.http_problem"),
            runtime,
            title: literal(traits["smithy.api#title"].as_str().unwrap_or(id)),
            description: match traits["smithy.api#documentation"].as_str() {
                None => "None".into(),
                Some(text) if text.contains('\n') || text.encode_utf16().count() > 100 => {
                    docstring(text)
                }
                Some(text) => literal(text),
            },
            version: literal(service["version"].as_str().unwrap_or_default()),
            groups,
            auth: configures_auth(service),
            optional: has(service, "smithplates.codegen.http#optionalRouteGroups"),
            native: has(service, "smithplates.codegen.http#nativeResponses"),
            signed,
            signed_json: ops.iter().any(|op| op.signed_json()),
            buffered: signed
                || ops
                    .iter()
                    .any(|op| op.request_blob.is_some_and(|b| !b.streaming)),
            blobs: ops.iter().any(|op| op.response_blob.is_some()),
            problems: errors.iter().any(|e| e.problem),
            errors,
            otel,
        })
    }
}

fn text(mut body: String) -> String {
    body.truncate(body.trim_end_matches('\n').len());
    body.push('\n');
    body
}

pub(crate) struct Cache<'a> {
    operations: OperationCache<'a, Operation<'a>>,
    schema: Option<RequestSchema>,
}

impl<'a> Cache<'a> {
    pub(crate) fn new(model: &'a Value) -> Self {
        Self {
            operations: OperationCache::new(model),
            schema: None,
        }
    }
}

pub fn render(
    v: &View<'_>,
    cache: &mut Cache<'_>,
    programs: &mut Programs,
) -> Result<String, String> {
    let Cache { operations, schema } = cache;
    let otel = Telemetry::new(v.settings);
    let ops = operations.select(
        v,
        |shapes, id| Operation::new(v, shapes, id, otel.enabled),
        |op| (op.tag, name(op.id)),
    )?;
    let s = &Service::new(v, ops, otel)?;
    let schema = move || match schema {
        Some(schema) => Ok(&*schema),
        slot => RequestSchema::new(v).map(|schema| &*slot.insert(schema)),
    };
    macro_rules! service_template {
        ($path:literal) => {{
            #[derive(Template)]
            #[template(path=$path,escape="none")]
            struct Page<'a> {
                s: &'a Service<'a>,
            }
            crate::expose!(Page<'_> { s });
            programs.page(v, $path, &Page { s }).map(text)
        }};
    }
    match v.template {
        "app_services.ssp" => service_template!("fastapi/app_services.py"),
        "app_factory.ssp" => service_template!("fastapi/app_factory.py"),
        "api_response.ssp" => service_template!("fastapi/api_response.py"),
        "api_exceptions.ssp" => service_template!("fastapi/api_exceptions.py"),
        "api_exception_handler.ssp" => service_template!("fastapi/api_exception_handler.py"),
        "apis/__init__.ssp" => Ok(format!(
            "# Generated by smithplates HTTP codegen. Do not edit.\n\"\"\"Generated HTTP route modules for {}.\"\"\"\n",
            s.name
        )),
        "fastapi/route_group_protocol.ssp" | "fastapi/route_group_routes.ssp" => {
            routes::render(v, s, ops, schema()?, programs)
        }
        "fastapi/websocket_routes.ssp" => websocket::render(v, s, ops, schema()?, programs),
        other => Err(format!("Unknown FastAPI template: {other}")),
    }
}
