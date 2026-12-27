//! TypeScript HTTP client deck. Both transports use the same request and response bindings.
use crate::{View, external::Programs, name, namespace};
use askama::Template;
use serde_json::Value;
use std::collections::BTreeSet;

mod auth;
mod request;
mod response;
#[cfg(test)]
mod tests;

use auth::{Auth, Scheme};
use request::Request;
use response::Variant;

const UNIT: &str = "smithy.api#Unit";
const WEBSOCKET: &str = "smithplates.codegen.http#websocket";

fn literal(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], "\\n");
    format!("\"{escaped}\"")
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn client_class(tag: &str) -> String {
    let prefix: String = tag.split(['_', '-']).map(capitalize).collect();
    format!("{prefix}ApiClient")
}

fn root_dir(v: &View<'_>) -> String {
    v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split('.')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

fn service_dir(v: &View<'_>) -> String {
    format!(
        "{}/{}/{}",
        root_dir(v),
        namespace(v.service).replace('.', "/"),
        v.strategy.member(name(v.service))
    )
}

#[derive(PartialEq)]
struct Import {
    class: String,
    module: String,
}

crate::expose!(Import { class, module });

impl Import {
    fn new(v: &View<'_>, id: &str, class: String) -> Self {
        let stem = v.strategy.member(name(id));
        let module = match v.settings["http"]["modelsPackageName"].as_str() {
            Some(package) => format!("{package}.{stem}"),
            None => {
                let sep = v.strategy.separator();
                let root = root_dir(v).replace('/', sep);
                let package = v.strategy.package(namespace(id));
                [root, package, stem]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(sep)
            }
        };
        Self { class, module }
    }

    fn model(v: &View<'_>, id: &str) -> Self {
        Self::new(v, id, v.strategy.class(name(id)))
    }
}

fn push_unique<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, member)| (key.as_str(), member))
}

fn target(member: &Value) -> Result<&str, String> {
    member["target"]
        .as_str()
        .ok_or_else(|| format!("Missing target in {member}"))
}

fn endpoint<'a>(op: &'a Value, key: &str) -> &'a str {
    op[key]["target"].as_str().unwrap_or(UNIT)
}

struct Group {
    field: String,
    class: String,
}

crate::expose!(Group { field, class });

fn groups(v: &View<'_>) -> Vec<Group> {
    v.operations
        .iter()
        .map(|id| {
            v.shape(id)["traits"]["smithy.api#tags"][0]
                .as_str()
                .unwrap_or("default")
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|tag| Group {
            field: format!("{}Client", v.strategy.member(tag)),
            class: client_class(tag),
        })
        .collect()
}

#[derive(Template)]
#[template(path = "ts_client/index.ts", escape = "none")]
struct Index {
    pkg: String,
    groups: Vec<Group>,
}

#[derive(Template)]
#[template(path = "ts_client/registry.ts", escape = "none")]
struct Registry {
    pkg: String,
    groups: Vec<Group>,
    axios: bool,
    auth: bool,
}

struct Binding {
    keys: Vec<String>,
    auth: Option<Auth>,
    variants: Vec<Variant>,
}

#[derive(Template)]
#[template(path = "ts_client/operation_bindings.ts", escape = "none")]
struct Bindings {
    schemes: Vec<Scheme>,
    operations: Vec<Binding>,
}

crate::expose!(Index { pkg, groups });
crate::expose!(Registry {
    pkg,
    groups,
    axios,
    auth
});
crate::expose!(Binding {
    keys,
    auth,
    variants
});
crate::expose!(Bindings {
    schemes,
    operations
});

impl Bindings {
    fn new(v: &View<'_>) -> Result<Self, String> {
        let schemes = auth::schemes(v)?;
        let mut operations = Vec::new();
        for id in v.operations {
            let op = v.shape(id);
            let mut keys = vec![literal(&v.strategy.function(name(id)))];
            push_unique(&mut keys, literal(name(id)));
            let auth = if !schemes.is_empty() && op["traits"][WEBSOCKET].is_null() {
                Some(Auth::new(v, id, &schemes)?)
            } else {
                None
            };
            operations.push(Binding {
                keys,
                auth,
                variants: response::variants(v, id)?,
            });
        }
        Ok(Self {
            schemes,
            operations,
        })
    }
}

#[derive(Template)]
#[template(path = "ts_client/client_response.ts", escape = "none")]
struct ClientResponse {
    pkg: String,
    imports: Vec<Import>,
}

crate::expose!(ClientResponse { pkg, imports });

impl ClientResponse {
    fn new(v: &View<'_>) -> Result<Self, String> {
        let mut imports = Vec::new();
        for id in v.operations {
            for variant in response::variants(v, id)? {
                if let Some(model) = variant.parser {
                    imports.push(Import::model(v, &model));
                }
            }
        }
        sort_imports(&mut imports);
        Ok(Self {
            pkg: service_dir(v),
            imports,
        })
    }
}

fn sort_imports(imports: &mut Vec<Import>) {
    imports.sort_by(|a, b| a.class.cmp(&b.class));
    imports.dedup_by(|a, b| a.class == b.class);
}

struct Method {
    method: String,
    verb: String,
    request: Request,
    data: Option<String>,
    result: String,
    uses_auth: bool,
    cookie: bool,
}

#[derive(Template)]
#[template(path = "ts_client/route_group.ts", escape = "none")]
struct RouteGroup {
    pkg: String,
    class: String,
    imports: Vec<Import>,
    axios: bool,
    auth: bool,
    uses_auth: bool,
    encode: bool,
    methods: Vec<Method>,
}

crate::expose!(Method {
    method,
    verb,
    request,
    data,
    result,
    uses_auth,
    cookie
});
crate::expose!(RouteGroup {
    pkg,
    class,
    imports,
    axios,
    auth,
    uses_auth,
    encode,
    methods
});

impl RouteGroup {
    fn new(v: &View<'_>, axios: bool) -> Result<Self, String> {
        let tag = v.tag.ok_or("TypeScript route group requires a tag")?;
        let schemes = auth::schemes(v)?;
        let mut imports = Vec::new();
        let mut methods = Vec::new();
        for id in v.operations {
            let op = v.shape(id);
            if !op["traits"][WEBSOCKET].is_null() {
                continue;
            }
            let request = Request::new(v, id)?;
            imports.extend(request.imports(v));
            let variants = response::variants(v, id)?;
            let mut types = Vec::new();
            for variant in &variants {
                if let Some(model) = &variant.parser {
                    imports.push(Import::new(v, model, variant.ty.clone()));
                }
                if variant.ty != "__empty__" {
                    push_unique(&mut types, variant.ty.as_str());
                }
            }
            if types.is_empty()
                || variants
                    .first()
                    .is_some_and(|first| first.ty == "__empty__")
            {
                types.push("void");
            }
            let auth = Auth::new(v, id, &schemes)?;
            let verb = op["traits"]["smithy.api#http"]["method"]
                .as_str()
                .ok_or_else(|| format!("{id}: missing HTTP method"))?
                .to_uppercase();
            methods.push(Method {
                method: v.strategy.function(name(id)),
                verb,
                data: request.body_expression(),
                request,
                result: types.join(" | "),
                uses_auth: !axios && auth.uses_auth,
                cookie: auth.cookie,
            });
        }
        sort_imports(&mut imports);
        Ok(Self {
            pkg: service_dir(v),
            class: client_class(tag),
            imports,
            axios,
            auth: !axios && !schemes.is_empty(),
            uses_auth: methods.iter().any(|m| m.uses_auth),
            encode: methods
                .iter()
                .any(|m| !m.request.labels.is_empty() || !m.request.queries.is_empty()),
            methods,
        })
    }
}

struct Socket {
    method: String,
    connection: String,
    params: String,
    path: String,
    message: String,
    fields: Vec<request::Member>,
    serialize: bool,
    output: Option<String>,
}

#[derive(Template)]
#[template(path = "ts_client/websocket.ts", escape = "none")]
struct Websocket {
    service: String,
    inputs: Vec<Import>,
    outputs: Vec<Import>,
    members: Vec<Import>,
    encode: bool,
    sockets: Vec<Socket>,
}

crate::expose!(Socket {
    method,
    connection,
    params,
    path,
    message,
    fields,
    serialize,
    output
});
crate::expose!(Websocket {
    service,
    inputs,
    outputs,
    members,
    encode,
    sockets
});

impl Websocket {
    fn new(v: &View<'_>) -> Result<Self, String> {
        let mut ws = Self {
            service: name(v.service).into(),
            inputs: vec![],
            outputs: vec![],
            members: vec![],
            encode: false,
            sockets: vec![],
        };
        for id in v.operations {
            let op = v.shape(id);
            if op["traits"][WEBSOCKET].is_null() {
                continue;
            }
            let request = Request::new(v, id)?;
            ws.encode |= !request.labels.is_empty();
            let params = request
                .labels
                .iter()
                .map(|m| format!("{}: string", m.param))
                .collect::<Vec<_>>()
                .join(", ");
            let class = v.strategy.class(name(id));
            let message = if let Some(doc) = &request.document {
                let ty = name(&doc.id).to_owned();
                push_unique(&mut ws.inputs, Import::new(v, &doc.id, ty.clone()));
                ty
            } else if !request.body.is_empty() {
                for import in request.message_imports(v) {
                    push_unique(&mut ws.members, import);
                }
                format!("{class}InputMessage")
            } else {
                String::new()
            };
            let output = endpoint(op, "output");
            let output = (output != UNIT).then(|| {
                let import = Import::model(v, output);
                let ty = import.class.clone();
                push_unique(&mut ws.outputs, import);
                ty
            });
            ws.sockets.push(Socket {
                method: capitalize(&v.strategy.function(name(id))),
                connection: format!("{class}Connection"),
                params,
                path: request.path,
                message,
                fields: if request.document.is_some() {
                    Vec::new()
                } else {
                    request.body
                },
                serialize: request.document.is_some(),
                output,
            });
        }
        Ok(ws)
    }
}

pub fn render(v: &View<'_>, programs: &mut Programs) -> Result<String, String> {
    let axios = v.template.starts_with("axios/");
    let rendered = match v.template {
        "model_validation.ssp" => {
            return programs.verbatim(
                v,
                "ts_client/model_validation.ts",
                include_str!("../templates/ts_client/model_validation.ts"),
            );
        }
        "clients/index.ssp" => {
            let page = Index {
                pkg: service_dir(v),
                groups: groups(v),
            };
            programs.page(v, "ts_client/index.ts", &page)
        }
        "fetch/client_registry.ssp" | "axios/client_registry.ssp" => {
            let page = Registry {
                pkg: service_dir(v),
                groups: groups(v),
                axios,
                auth: !axios && !auth::schemes(v)?.is_empty(),
            };
            programs.page(v, "ts_client/registry.ts", &page)
        }
        "operation_bindings.ssp" => {
            programs.page(v, "ts_client/operation_bindings.ts", &Bindings::new(v)?)
        }
        "client_response.ssp" => {
            programs.page(v, "ts_client/client_response.ts", &ClientResponse::new(v)?)
        }
        "websocket_client.ssp" => programs.page(v, "ts_client/websocket.ts", &Websocket::new(v)?),
        "fetch/route_group_client.ssp" | "axios/route_group_client.ssp" => {
            programs.page(v, "ts_client/route_group.ts", &RouteGroup::new(v, axios)?)
        }
        other => return Err(format!("Unsupported TypeScript client template: {other}")),
    };
    let mut text = rendered.map_err(|err| format!("{}: {err}", v.template))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}
