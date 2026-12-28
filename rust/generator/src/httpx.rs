//! Python HTTP clients. The selected deck determines transport and sync mode.
use crate::{View, external::Programs, name, namespace};
use askama::Template;
use serde_json::Value;
use std::collections::BTreeSet;

mod bindings;
mod route;
#[cfg(test)]
mod tests;
mod websocket;
use bindings::{Operation, fields, json_name, target};

pub fn render(v: &View<'_>, programs: &mut Programs) -> Result<String, String> {
    let common = Common::new(v)?;
    let mut operations = v
        .operations
        .iter()
        .map(|id| Operation::new(v, id, common.auth))
        .collect::<Result<Vec<_>, _>>()?;
    operations.sort_by_key(|op| (op.tag, op.name));
    let signed = operations.iter().any(|op| !op.ws && op.signature.is_some());
    let rendered = match v.template {
        "__init__.ssp" => programs.page(v, "httpx/__init__.txt", &Init { signed }),
        "client_registry.ssp" | "httpx/sync_client_registry.ssp" => {
            let page = Registry::new(v, &common, &operations, signed);
            programs.page(v, "httpx/client_registry.txt", &page)
        }
        "client_response.ssp" => {
            let page = Response::new(v, &common, &operations)?;
            programs.page(v, "httpx/client_response.txt", &page)
        }
        "websocket_client.ssp" => {
            let page = websocket::client(v, &common, &operations);
            programs.page(v, "httpx/websocket_client.txt", &page)
        }
        "httpx/route_group_client.ssp" | "httpx/sync_route_group_client.ssp" => {
            let page = route::client(v, &common, &mut operations)?;
            programs.page(v, "httpx/route_group_client.txt", &page)
        }
        other => return Err(format!("unknown Python HTTP client template: {other}")),
    }
    .map_err(|e| format!("{}: {e}", v.template))?;
    Ok(format!("{}\n", rendered.trim_end()))
}

struct Common<'a> {
    package: String,
    service: &'a str,
    auth: bool,
    library: &'a str,
    sync: bool,
    response_names: Framework,
    telemetry: Telemetry,
}

crate::expose!(Common<'_> {
    package, service, auth, library, telemetry,
} methods { binding_name, validator_name } computed { service_literal: Text });

impl<'a> Common<'a> {
    fn new(v: &'a View<'_>) -> Result<Self, String> {
        let client = &v.settings["http"]["client"];
        let library = client["httpLibrary"]
            .as_str()
            .unwrap_or_else(|| match v.variant {
                "" => "httpx",
                variant => variant.trim_end_matches(".sync"),
            });
        if !matches!(library, "httpx" | "httpx2") {
            return Err(format!("unsupported Python HTTP library: {library}"));
        }
        let traits = &v.shape(v.service)["traits"];
        let auth = [
            "smithy.api#httpBearerAuth",
            "smithy.api#httpApiKeyAuth",
            "smithplates.codegen.http#httpCookieAuth",
        ]
        .iter()
        .any(|id| traits.get(*id).is_some());
        let service = name(v.service);
        let signal = |key: &str, default| {
            client["openTelemetry"][key]
                .as_bool()
                .or_else(|| v.settings["openTelemetry"][key].as_bool())
                .unwrap_or(default)
        };
        let enabled = signal("enabled", false);
        let traces = enabled && signal("traces", true);
        let metrics = enabled && signal("metrics", true);
        Ok(Self {
            package: format!("{}.{}", v.package, v.strategy.member(service)),
            service,
            auth,
            library,
            sync: v.template.starts_with("httpx/sync_"),
            // Route pages see one tag, while client_response sees the whole service.
            // Both receive the same reachable model set.
            response_names: Framework {
                reserved: v
                    .models
                    .iter()
                    .map(|id| v.strategy.class(name(id)))
                    .collect(),
            },
            telemetry: Telemetry {
                enabled: traces || metrics,
                traces,
                metrics,
                module: format!("{}smithplates.codegen", root_prefix(v)),
            },
        })
    }

    fn service_literal(&self) -> String {
        literal(self.service)
    }

    fn binding_name(&self, method: &str) -> String {
        self.response_names.fresh(&format!("{method}_binding"))
    }

    fn validator_name(&self, model: &str) -> String {
        self.response_names
            .fresh(&format!("_validate_{model}_response"))
    }
}

struct Telemetry {
    enabled: bool,
    traces: bool,
    metrics: bool,
    module: String,
}

crate::expose!(Telemetry {
    enabled, traces, module,
} computed { traces_flag: Text, metrics_flag: Text });

impl Telemetry {
    fn traces_flag(&self) -> &'static str {
        if self.traces { "True" } else { "False" }
    }

    fn metrics_flag(&self) -> &'static str {
        if self.metrics { "True" } else { "False" }
    }
}

fn literal(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

fn root_prefix(v: &View<'_>) -> String {
    v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split(['.', '/'])
        .filter(|part| !part.is_empty())
        .map(|part| format!("{part}."))
        .collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Import {
    class_name: String,
    module: String,
}

crate::expose!(Import { class_name, module });

impl Import {
    fn new(v: &View<'_>, id: &str) -> Self {
        // A service package override does not relocate shared models.
        let package = v.settings["http"]["modelsPackageName"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}{}", root_prefix(v), v.strategy.package(namespace(id))));
        let filename = v.strategy.file(name(id));
        Self {
            class_name: v.strategy.class(name(id)),
            module: format!("{package}.{}", filename.trim_end_matches(".py")),
        }
    }
}

#[derive(Default)]
struct Framework {
    reserved: BTreeSet<String>,
}

impl Framework {
    fn fresh(&self, base: &str) -> String {
        let mut value = base.to_owned();
        while self.reserved.contains(&value) {
            value.push('_');
        }
        value
    }

    fn local(&self, name: &str) -> String {
        if self.reserved.contains(name) {
            self.fresh(&format!("_{name}"))
        } else {
            name.to_owned()
        }
    }

    fn binding(&self, name: &str) -> String {
        if self.reserved.contains(name) {
            format!("{name} as {}", self.local(name))
        } else {
            name.to_owned()
        }
    }
}

fn client_class(tag: &str) -> String {
    let mut result = String::new();
    for segment in tag.split(['-', '_']) {
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            result.extend(first.to_uppercase());
            result.push_str(chars.as_str());
        }
    }
    result + "ApiClient"
}

#[derive(Template)]
#[template(path = "httpx/__init__.txt", escape = "none")]
struct Init {
    signed: bool,
}

crate::expose!(Init { signed });

struct Group {
    class_name: String,
    module: String,
    attribute: String,
    signed: bool,
}

crate::expose!(Group {
    class_name,
    module,
    attribute,
    signed
});

#[derive(Template)]
#[template(path = "httpx/client_registry.txt", escape = "none")]
struct Registry<'a> {
    common: &'a Common<'a>,
    groups: Vec<Group>,
    signed: bool,
    registry: &'static str,
    factory: &'static str,
    client_type: &'static str,
}

crate::expose!(Registry<'_> { common, groups, signed, registry, factory, client_type });

impl<'a> Registry<'a> {
    fn new(v: &View<'_>, common: &'a Common<'_>, ops: &[Operation<'_>], signed: bool) -> Self {
        let tags = ops.iter().map(|op| op.tag).collect::<BTreeSet<_>>();
        let groups = tags
            .into_iter()
            .map(|tag| {
                let stem = v.strategy.member(tag);
                let attribute = format!("{stem}_client");
                Group {
                    class_name: client_class(tag),
                    module: if common.sync {
                        format!("{stem}_sync_client")
                    } else {
                        attribute.clone()
                    },
                    attribute,
                    signed: ops
                        .iter()
                        .any(|op| op.tag == tag && !op.ws && op.signature.is_some()),
                }
            })
            .collect();
        let (registry, factory, client_type) = if common.sync {
            ("SyncApiClients", "create_sync_api_clients", "Client")
        } else {
            ("ApiClients", "create_api_clients", "AsyncClient")
        };
        Self {
            common,
            groups,
            signed,
            registry,
            factory,
            client_type,
        }
    }
}

#[derive(Template)]
#[template(path = "httpx/client_response.txt", escape = "none")]
struct Response<'a> {
    common: &'a Common<'a>,
    fw: Framework,
    models: BTreeSet<Import>,
    validators: Vec<Validator>,
    enums: BTreeSet<String>,
    bindings: Vec<ResponseBinding>,
    roots: BTreeSet<(String, String)>,
    signed_json: bool,
    binary: bool,
    uploads: bool,
    masked: bool,
    multipart: bool,
    member_json: bool,
}

crate::expose!(Response<'_> {
    common, fw, models, validators, enums, bindings, roots, signed_json, binary, uploads, masked, multipart, member_json,
});

struct Validator {
    model: String,
    function: String,
    import: Option<String>,
}

crate::expose!(Validator {
    model,
    function,
    import
});

impl Validator {
    fn new(v: &View<'_>, common: &Common<'_>, id: &str) -> Self {
        let model = v.strategy.class(name(id));
        let (function, import) = match v.shape(id)["type"].as_str() {
            Some("union") => {
                let suffix = v.strategy.member(name(id));
                let suffix = suffix.strip_suffix('_').unwrap_or(&suffix);
                let module = Import::new(v, id).module;
                // Operation constants end in _binding, as can union validator names.
                let alias = common.validator_name(&model);
                let import = format!("from {module} import validate_{suffix} as {alias}");
                (alias, Some(import))
            }
            Some("enum" | "intEnum") => (common.validator_name(&model), None),
            _ => (format!("{model}.model_validate"), None),
        };
        Self {
            model,
            function,
            import,
        }
    }
}

struct ResponseBinding {
    method: String,
    annotation: String,
    validators: Vec<Validator>,
    empty: bool,
    blob_status: Option<u64>,
}

crate::expose!(ResponseBinding {
    method,
    annotation,
    validators,
    empty,
    blob_status
});

impl ResponseBinding {
    fn new(v: &View<'_>, common: &Common<'_>, op: &Operation<'_>) -> Self {
        let validators: Vec<_> = op
            .response_models()
            .map(|id| Validator::new(v, common, id))
            .collect();
        let blob_status = op.response.filter(|b| !b.streaming).map(|_| op.status);
        let empty = op.empty_response();
        Self {
            method: op.method.clone(),
            annotation: op.response_type(v, None),
            validators,
            empty,
            blob_status,
        }
    }
}

impl<'a> Response<'a> {
    fn new(v: &View<'_>, common: &'a Common<'_>, ops: &[Operation<'_>]) -> Result<Self, String> {
        let mut models = BTreeSet::new();
        let mut enums = BTreeSet::new();
        let mut validators = Vec::new();
        let mut roots = BTreeSet::new();
        for op in ops {
            for id in op.response_models() {
                let model = Import::new(v, id);
                if matches!(v.shape(id)["type"].as_str(), Some("enum" | "intEnum")) {
                    enums.insert(model.class_name.clone());
                }
                if !op.ws {
                    let body = fields(v.shape(id))
                        .filter(|(_, f)| f["traits"]["smithy.api#httpHeader"].is_null())
                        .collect::<Vec<_>>();
                    for &(key, field) in &body {
                        let traits = &field["traits"];
                        if !traits["smithplates.codegen.http#jsonRoot"].is_null()
                            || !traits["smithy.api#httpPayload"].is_null()
                        {
                            if body.len() != 1 {
                                return Err(format!(
                                    "{}: a JSON root must be the only response body member",
                                    op.name
                                ));
                            }
                            roots.insert((
                                literal(&model.class_name),
                                literal(json_name(key, field)),
                            ));
                        }
                    }
                }
                if models.insert(model) {
                    validators.push(Validator::new(v, common, id));
                }
            }
        }
        let fw = Framework {
            reserved: models
                .iter()
                .map(|model| model.class_name.clone())
                .collect(),
        };
        let rest = ops.iter().filter(|op| !op.ws);
        let bindings = rest
            .clone()
            .filter(|op| op.parses_response())
            .map(|op| ResponseBinding::new(v, common, op))
            .collect();
        Ok(Self {
            common,
            fw,
            models,
            enums,
            validators,
            bindings,
            roots,
            signed_json: rest.clone().any(Operation::signed_json),
            binary: rest
                .clone()
                .any(|op| op.response.is_some_and(|b| !b.streaming)),
            uploads: rest.clone().any(Operation::upload),
            masked: rest.clone().any(|op| op.masked),
            multipart: rest.clone().any(|op| op.multipart.is_some()),
            member_json: rest.clone().any(Operation::member_json),
        })
    }
}
