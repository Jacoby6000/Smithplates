//! Python HTTP clients. The selected deck determines transport and sync mode.
use crate::{
    View, external::Programs, name, namespace, planner::OperationCache, py_bindings::response,
};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::rc::Rc;

mod bindings;
mod route;
#[cfg(test)]
mod tests;
mod websocket;
use bindings::{Operation, fields, json_name, target};

pub(crate) struct Cache<'a> {
    operations: OperationCache<'a, Operation<'a>>,
}

impl<'a> Cache<'a> {
    pub(crate) fn new(model: &'a Value) -> Self {
        Self {
            operations: OperationCache::new(model),
        }
    }

    fn select(&mut self, v: &View<'_>, auth: bool) -> Result<&[Rc<Operation<'a>>], String> {
        self.operations.select(
            v,
            |shapes, id| Operation::new(v, shapes, id, auth),
            |op| (op.tag, op.name),
        )
    }
}

pub fn render(
    v: &View<'_>,
    cache: &mut Cache<'_>,
    programs: &mut Programs,
) -> Result<String, String> {
    let common = Common::new(v)?;
    let operations = cache.select(v, common.auth)?;
    let signed = operations.iter().any(|op| !op.ws && op.signature.is_some());
    let rendered = match v.template {
        "__init__.ssp" => programs.page(v, "httpx/__init__.txt", &Init { signed }),
        "client_registry.ssp" | "httpx/sync_client_registry.ssp" => {
            let page = Registry::new(v, &common, operations, signed);
            programs.page(v, "httpx/client_registry.txt", &page)
        }
        "client_response.ssp" => Response::render_page(v, &common, operations, programs),
        "websocket_client.ssp" => {
            let page = websocket::client(v, &common, operations);
            programs.page(v, "httpx/websocket_client.txt", &page)
        }
        "httpx/route_group_client.ssp" | "httpx/sync_route_group_client.ssp" => {
            let page = route::client(v, &common, operations)?;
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
        unmangled(format!("{method}_binding"))
    }

    fn validator_name(&self, model: &str) -> String {
        format!("_validate_{model}_response")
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

// Python mangles leading double underscores even on qualified attributes in a class.
fn unmangled(mut symbol: String) -> String {
    if symbol.starts_with("__") && !symbol.ends_with("__") {
        symbol.push_str("__");
    }
    symbol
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
    fn new(v: &View<'_>, common: &'a Common<'_>, ops: &[Rc<Operation<'_>>], signed: bool) -> Self {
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
    models: Vec<&'a Import>,
    validators: Vec<&'a Validator>,
    enums: BTreeSet<String>,
    error_sets: Vec<ErrorSet<'a>>,
    bindings: Vec<ResponseBinding<'a>>,
    roots: BTreeSet<(String, String)>,
    signed_json: bool,
    binary: bool,
    uploads: bool,
    masked: bool,
    multipart: bool,
    member_json: bool,
}

crate::expose!(Response<'_> {
    common, fw, models, validators, enums, error_sets, bindings, roots, signed_json, binary, uploads, masked, multipart, member_json,
});

struct Validator {
    source: Import,
    type_name: String,
    model: String,
    mapping: String,
    function: String,
    import: Option<String>,
    is_enum: bool,
}

crate::expose!(Validator {
    source,
    type_name,
    model,
    mapping,
    function,
    import,
    is_enum
});

impl Validator {
    fn new(v: &View<'_>, common: &Common<'_>, fw: &mut Framework, id: &str) -> Self {
        let mut reserve = |base: &str| {
            let symbol = fw.fresh(base);
            fw.reserved.insert(symbol.clone());
            symbol
        };
        let source = Import::new(v, id);
        // Keep Python's special module names out of the response module's globals.
        let model = if source.class_name.starts_with("__") {
            reserve(&format!("_model{}", source.class_name))
        } else {
            reserve(&source.class_name)
        };
        let mapping = reserve(&format!("_v_{model}"));
        let kind = v.shape(id)["type"].as_str();
        let is_enum = matches!(kind, Some("enum" | "intEnum"));
        let function = if is_enum || kind == Some("union") {
            reserve(&common.validator_name(&model))
        } else {
            format!("{model}.model_validate")
        };
        let import = (kind == Some("union")).then(|| {
            let suffix = crate::py_models::union_suffix(v, id);
            format!(
                "from {} import validate_{suffix} as {function}",
                source.module
            )
        });
        Self {
            source,
            model,
            type_name: crate::py_bindings::response_key(v, id).to_owned(),
            mapping,
            function,
            import,
            is_enum,
        }
    }
}

struct ErrorSet<'a> {
    model: String,
    mapping: String,
    validators: Vec<&'a Validator>,
}

crate::expose!(ErrorSet<'_> { model, mapping, validators });

struct ResponseBinding<'a> {
    method: &'a str,
    alias: Option<&'a str>,
    decoder: Rc<Decoder<'a>>,
}

// Keep the decoder fields available directly on each external template binding.
impl<'a> std::ops::Deref for ResponseBinding<'a> {
    type Target = Decoder<'a>;

    fn deref(&self) -> &Self::Target {
        &self.decoder
    }
}

struct Decoder<'a> {
    annotation: String,
    validators: Vec<&'a Validator>,
    infer: bool,
    mapping: String,
    empty: bool,
    blob_status: Option<u64>,
}

crate::expose!(ResponseBinding<'_> {
    method,
    alias,
    annotation,
    validators,
    infer,
    mapping,
    empty,
    blob_status
});

impl<'a> Decoder<'a> {
    fn new(
        op: &Operation<'_>,
        models: &'a BTreeMap<&str, Validator>,
        empty_map: &str,
        errors: Option<&ErrorSet<'a>>,
    ) -> Self {
        let success = op.success_model().into_iter();
        let mut validators = Vec::with_capacity(success.len() + op.errors.len());
        validators.extend(success.map(|id| &models[id]));
        if errors.is_none() {
            validators.extend(op.errors.iter().map(|id| &models[*id]));
        }
        let blob_status = op.response.filter(|b| !b.streaming).map(|_| op.status);
        let empty = op.empty_response();
        let types = blob_status
            .iter()
            .map(|_| "bytes".to_owned())
            .chain(validators.iter().map(|v| v.model.clone()))
            .chain(errors.map(|e| e.model.clone()));
        let annotation = op.response_type(types);
        let entries: Vec<_> = validators
            .iter()
            .map(|v| v.mapping.as_str())
            .chain(errors.map(|e| e.mapping.as_str()))
            .chain(empty.then_some(empty_map))
            .collect();
        let mapping = match entries.as_slice() {
            [] => "{}".to_owned(),
            [one] => (*one).to_owned(),
            _ => format!("{{**{}}}", entries.join(", **")),
        };
        // External pages still see every validator, in response order.
        if let Some(errors) = errors {
            validators.extend_from_slice(&errors.validators);
        }
        Self {
            annotation,
            infer: entries.len() == 1 && blob_status.is_none(),
            mapping,
            validators,
            empty,
            blob_status,
        }
    }
}

fn response_bindings<'a>(
    v: &View<'_>,
    parsed: impl Iterator<Item = &'a Operation<'a>>,
    validators: &'a BTreeMap<&str, Validator>,
    fw: &Framework,
) -> Result<(Vec<ResponseBinding<'a>>, Vec<ErrorSet<'a>>), String> {
    let mut first = BTreeMap::new();
    let mut contracts = Vec::new();
    let mut uses = BTreeMap::new();
    for op in parsed {
        // Error IDs already include service errors in registry order.
        let key = (
            response::success(v, op.output, op.status, op.ws)?,
            op.response.map(|b| b.streaming),
            op.extra_204(),
            &op.errors,
        );
        let original = *first.entry(key).or_insert_with(|| {
            if op.errors.len() > 1 {
                *uses.entry(&op.errors).or_insert(0) += 1;
            }
            contracts.len()
        });
        contracts.push((op, original));
    }
    let error_sets: BTreeMap<_, _> = uses
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .enumerate()
        .map(|(index, (ids, _))| {
            let group = ErrorSet {
                model: fw.fresh(&format!("_Errors{index}")),
                mapping: fw.fresh(&format!("_errors{index}")),
                validators: ids.iter().map(|id| &validators[id]).collect(),
            };
            (ids, group)
        })
        .collect();
    let empty_map = fw.fresh("_empty");
    let mut bindings: Vec<ResponseBinding<'_>> = Vec::with_capacity(contracts.len());
    for (op, original) in contracts {
        let (alias, decoder) = if let Some(binding) = bindings.get(original) {
            (Some(binding.method), Rc::clone(&binding.decoder))
        } else {
            let errors = error_sets.get(&op.errors);
            (
                None,
                Rc::new(Decoder::new(op, validators, &empty_map, errors)),
            )
        };
        bindings.push(ResponseBinding {
            method: &op.method,
            alias,
            decoder,
        });
    }
    Ok((bindings, error_sets.into_values().collect()))
}

impl Response<'_> {
    fn render_page(
        v: &View<'_>,
        common: &Common<'_>,
        ops: &[Rc<Operation<'_>>],
        programs: &mut Programs,
    ) -> Result<String, String> {
        let ops = ops.iter().map(Rc::as_ref);
        let rest = ops.clone().filter(|op| !op.ws);
        let parsed = rest.clone().filter(|op| op.parses_response());
        // Keep fixed names in client_response.py free of model and validator aliases.
        const FIXED: &str = "ClientResponseError ResponseBinding parse_client_response
            body_adapter dump_members body_exclusions signed_json_bytes
            _prepare_members _prepare_signed_json _client_call _client_failure
            _prepare_request _parse_response _otel _otel_http
            CancelledError Iterator contextmanager nullcontext math
            Exception ValueError BaseException TimeoutError ConnectionError
            bool bytes dict enumerate float frozenset getattr int isinstance list object
            set str tuple type";
        let mut fw = Framework {
            reserved: FIXED
                .split_ascii_whitespace()
                .chain([common.library])
                .map(str::to_owned)
                .chain(parsed.clone().map(|op| common.binding_name(&op.method)))
                .collect(),
        };
        let mut enums = BTreeSet::new();
        let mut validators = BTreeMap::new();
        let mut roots = BTreeSet::new();
        // A shared REST and WebSocket output needs REST body validation.
        for op in rest.clone().chain(ops.filter(|op| op.ws)) {
            for id in op.response_models() {
                let Entry::Vacant(entry) = validators.entry(id) else {
                    continue;
                };
                let validator = entry.insert(Validator::new(v, common, &mut fw, id));
                if validator.is_enum {
                    enums.insert(validator.type_name.clone());
                }
                if !op.ws
                    && let Some(root) = json_root(v.shape(id), op.name)?
                {
                    roots.insert((literal(&validator.type_name), literal(root)));
                }
            }
        }
        let (bindings, error_sets) = response_bindings(v, parsed, &validators, &fw)?;
        // Keep validators in the same order as route imports.
        let mut validators: Vec<_> = validators.values().collect();
        validators.sort_by_key(|validator| &validator.source);
        let mut models: Vec<_> = validators.iter().map(|v| &v.source).collect();
        models.dedup();
        let page = Response {
            common,
            fw,
            models,
            enums,
            validators,
            error_sets,
            bindings,
            roots,
            signed_json: rest.clone().any(Operation::signed_json),
            binary: rest
                .clone()
                .any(|op| op.response.is_some_and(|b| !b.streaming)),
            uploads: rest.clone().any(Operation::upload),
            masked: rest.clone().any(|op| op.masked(v)),
            multipart: rest.clone().any(|op| op.multipart.is_some()),
            member_json: rest.clone().any(Operation::member_json),
        };
        programs.page(v, "httpx/client_response.txt", &page)
    }
}

fn json_root<'a>(shape: &'a Value, operation: &str) -> Result<Option<&'a str>, String> {
    let mut root = None;
    let mut members = 0;
    for (key, field) in fields(shape) {
        let traits = &field["traits"];
        if !traits["smithy.api#httpHeader"].is_null() {
            continue;
        }
        members += 1;
        if !traits["smithplates.codegen.http#jsonRoot"].is_null()
            || !traits["smithy.api#httpPayload"].is_null()
        {
            root = Some(json_name(key, field));
        }
    }
    if root.is_some() && members != 1 {
        return Err(format!(
            "{operation}: a JSON root must be the only response body member"
        ));
    }
    Ok(root)
}
