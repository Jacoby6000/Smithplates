use super::bindings::{Binding, Body, Types};
use super::*;
use std::borrow::Cow;
use std::sync::LazyLock;

struct Mode {
    prefix: &'static str,
    wait: &'static str,
    client: &'static str,
    manager: &'static str,
    iterator: &'static str,
    iterable: &'static str,
    iter_bytes: &'static str,
    read: &'static str,
    close: &'static str,
}

crate::expose!(Mode {
    prefix,
    wait,
    client,
    manager,
    iterator,
    iterable,
    iter_bytes,
    read,
    close
});

impl Mode {
    fn new(sync: bool) -> Self {
        if sync {
            Self {
                prefix: "",
                wait: "",
                client: "Client",
                manager: "contextmanager",
                iterator: "Iterator",
                iterable: "Iterable",
                iter_bytes: "iter_bytes",
                read: "read",
                close: "close",
            }
        } else {
            Self {
                prefix: "async ",
                wait: "await ",
                client: "AsyncClient",
                manager: "asynccontextmanager",
                iterator: "AsyncIterator",
                iterable: "AsyncIterable",
                iter_bytes: "aiter_bytes",
                read: "aread",
                close: "aclose",
            }
        }
    }
}

#[derive(Template)]
#[template(path = "httpx/route_group_client.txt", escape = "none")]
pub(super) struct Route<'a> {
    common: &'a Common<'a>,
    mode: Mode,
    fw: Framework,
    models: BTreeSet<Import>,
    class_name: String,
    methods: Vec<Method>,
    uploads: bool,
    downloads: bool,
    decimal: bool,
    datetime: bool,
    query: bool,
    encode_query: bool,
    path_labels: bool,
    uses_auth: bool,
    signed: bool,
    signed_json: bool,
    masked: bool,
    member_json: bool,
    has_bindings: bool,
    cast: bool,
    headers: String,
    url: String,
    content: String,
    request: String,
    indent: &'static str,
    pad: &'static str,
}

crate::expose!(Route<'_> {
    common, mode, fw, models, class_name, methods, uploads, downloads, decimal, datetime, query,
    encode_query, path_labels, uses_auth, signed, signed_json, masked, member_json, has_bindings, cast, headers,
    url, content, request, indent, pad,
});

struct Method {
    method: String,
    name_literal: String,
    uri_literal: String,
    verb: String,
    status: u64,
    params: Vec<String>,
    documentation: Option<String>,
    annotation: String,
    result_type: String,
    signature: Option<String>,
    signature_label: bool,
    blob: bool,
    body: String,
    omitted: String,
    optional_blob: bool,
    media: Option<String>,
    needs_headers: bool,
    header_lines: String,
    path_lines: String,
    query_lines: String,
    upload: bool,
    download: bool,
    parses_response: bool,
    multipart: bool,
    argument: String,
    blob_arg: String,
    cast: bool,
}

crate::expose!(Method {
    method,
    name_literal,
    uri_literal,
    verb,
    status,
    params,
    documentation,
    annotation,
    result_type,
    signature,
    signature_label,
    blob,
    body,
    omitted,
    optional_blob,
    media,
    needs_headers,
    header_lines,
    path_lines,
    query_lines,
    upload,
    download,
    parses_response,
    multipart,
    argument,
    blob_arg,
    cast,
});

pub(super) fn client<'a>(
    v: &View<'_>,
    common: &'a Common<'_>,
    operations: &[Rc<Operation<'_>>],
) -> Result<Route<'a>, String> {
    let tag = v.tag.ok_or("missing route group tag")?;
    let mode = Mode::new(common.sync);
    let mut types = Types::default();
    let mut fw = Framework::default();
    let routes: Vec<_> = operations
        .iter()
        .filter(|op| !op.ws)
        .map(|op| op.for_route(common.telemetry.enabled))
        .collect();
    for op in &routes {
        fw.reserved.extend(op.names());
        types
            .imports
            .extend(op.response_models().map(|id| Import::new(v, id)));
        if matches!(op.body, Body::Document | Body::Nested) {
            types.imports.insert(Import::new(v, op.input));
        }
        for m in &op.members {
            if op.request.is_none() || m.binding != Binding::Payload {
                types.add(
                    v,
                    m,
                    m.binding != Binding::Payload || op.body == Body::Members,
                );
            }
        }
    }
    fw.reserved
        .extend(types.imports.iter().map(|model| model.class_name.clone()));
    let rest = routes.iter().map(Cow::as_ref);
    let signed = rest.clone().any(|op| op.signature.is_some());
    let methods = rest
        .clone()
        .map(|op| op.render_method(v, &fw, &mode))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Route {
        common,
        mode,
        models: types.imports,
        class_name: client_class(tag),
        uploads: rest.clone().any(Operation::upload),
        downloads: rest.clone().any(Operation::download),
        decimal: types.decimal,
        datetime: types.datetime,
        query: operations.iter().any(|op| op.has(Binding::Query)),
        encode_query: rest
            .clone()
            .any(|op| op.builds_query() && !op.query_mapping()),
        path_labels: operations.iter().any(|op| op.has(Binding::Label)),
        uses_auth: rest.clone().any(|op| op.auth),
        signed,
        signed_json: rest.clone().any(Operation::signed_json),
        masked: rest.clone().any(|op| op.masked(v)),
        member_json: rest.clone().any(Operation::member_json),
        has_bindings: rest.clone().any(Operation::parses_response),
        cast: !methods.is_empty(),
        headers: fw.local("headers"),
        url: fw.local("request_url"),
        content: fw.fresh("_payload_bytes"),
        request: fw.local("request"),
        indent: if common.telemetry.enabled {
            "            "
        } else {
            "        "
        },
        pad: if common.telemetry.enabled {
            "        "
        } else {
            ""
        },
        fw,
        methods,
    })
}

crate::expose!(Framework {} methods { fresh, binding, local } computed { builtins: TextList });

impl Framework {
    fn builtins(&self) -> impl Iterator<Item = &str> {
        [
            "anext", "bool", "bytes", "dict", "float", "int", "len", "list", "object", "str",
            "tuple",
        ]
        .into_iter()
        .filter(|s| self.reserved.contains(*s))
    }

    fn annotation(&self, ty: &str) -> String {
        static WORD: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"\w+").unwrap());
        if self.builtins().next().is_none() {
            return ty.to_owned();
        }
        WORD.replace_all(ty, |m: &regex::Captures<'_>| {
            if self.builtins().any(|s| s == &m[0]) {
                self.local(&m[0])
            } else {
                m[0].to_string()
            }
        })
        .into_owned()
    }
}

impl Operation<'_> {
    fn builds_query(&self) -> bool {
        self.auth || self.has(Binding::Query)
    }

    fn query_mapping(&self) -> bool {
        self.builds_query()
            && (self.signature.is_some() || self.request.is_some() || self.response.is_some())
    }

    fn names(&self) -> BTreeSet<String> {
        self.members
            .iter()
            .map(|m| m.param.clone())
            .chain(self.document_param.clone())
            .chain([self.method.clone()])
            .collect()
    }

    // Rename only flattened Python parameters. Smithy names remain wire keys.
    fn for_route(&self, telemetry: bool) -> Cow<'_, Self> {
        let mut runtime = BTreeSet::from(["self"]);
        if self.has(Binding::Header) {
            runtime.insert("str");
        }
        if self.has(Binding::Label) {
            runtime.insert("_encode_path_label");
        }
        if self.has(Binding::Query) {
            runtime.insert("_serialize_query_value");
        }
        if self.query_mapping() {
            runtime.insert("tuple");
        }
        if self.builds_query()
            && !self
                .bound(Binding::Query)
                .any(|m| Some(m.key) == self.signature)
        {
            runtime.extend(["quote", "urlencode"]);
        }
        if self.auth {
            runtime.extend(["apply_operation_auth", "get_auth_verifier"]);
            runtime.insert(if !self.traits["smithy.api#optionalAuth"].is_null() {
                "authenticate_optional_request"
            } else {
                "authenticate_required_request"
            });
        }
        runtime.insert(if self.response.is_some() {
            "bytes"
        } else {
            "dispatch_api_response"
        });
        if telemetry {
            runtime.extend([
                "_client_call",
                "_prepare_request",
                "_parse_response",
                "_client_failure",
                "_otel_server",
            ]);
        } else {
            runtime.insert("parse_client_response");
        }
        if !self
            .members
            .iter()
            .map(|m| m.param.as_str())
            .chain(self.document_param.as_deref())
            .any(|name| runtime.contains(name))
        {
            return Cow::Borrowed(self);
        }
        let names = Framework {
            reserved: self.names(),
        };
        let mut route = self.clone();
        for param in route
            .members
            .iter_mut()
            .map(|m| &mut m.param)
            .chain(route.document_param.iter_mut())
        {
            if runtime.contains(param.as_str()) {
                *param = names.fresh(param);
            }
        }
        Cow::Owned(route)
    }

    fn params(
        &self,
        v: &View<'_>,
        fw: &Framework,
        mode: &Mode,
        signature: Option<&str>,
    ) -> Vec<String> {
        let mut params = Vec::new();
        let mut push = |name: &str, ty: &str| params.push(format!("{name}: {}", fw.annotation(ty)));
        let route = self
            .members
            .iter()
            .filter(|m| m.binding != Binding::Payload && Some(m.key) != self.signature)
            .collect::<Vec<_>>();
        let last_required = route
            .iter()
            .rposition(|m| m.required || m.binding != Binding::Query);
        for (i, m) in route.into_iter().enumerate() {
            let mut ty = m.annotation(v, fw);
            if self.body == Body::Empty && last_required.is_none_or(|index| i > index) {
                ty.push_str(" = None");
            }
            push(&m.param, &ty);
        }
        if let Some(param) = &self.document_param {
            let mut ty = if self.body == Body::Nested {
                v.strategy.class(name(target(self.members[0].field)))
            } else {
                v.strategy.class(name(self.input))
            };
            if self.body == Body::Nested && !self.members.iter().any(|m| m.required) {
                ty.push_str(" | None = None");
            }
            push(param, &ty);
        } else {
            for m in self.bound(Binding::Payload) {
                let ty = if self.upload() {
                    format!(
                        "{}[bytes]{}",
                        fw.local(mode.iterable),
                        if m.required { "" } else { " | None" }
                    )
                } else {
                    m.annotation(v, fw)
                };
                push(&m.param, &ty);
            }
        }
        if let Some(param) = signature {
            push(param, "str | None = None");
        }
        params
    }

    fn render_method(&self, v: &View<'_>, fw: &Framework, mode: &Mode) -> Result<Method, String> {
        let lookup = |key: &str| {
            self.members
                .iter()
                .find(|m| m.key == key)
                .map(|m| m.param.clone())
                .ok_or_else(|| format!("{}: unknown input member '{key}'", self.name))
        };
        let signature = self.signature.map(lookup).transpose()?;
        let first = self.bound(Binding::Payload).next();
        let body = self
            .document_param
            .clone()
            .or_else(|| first.map(|m| m.param.clone()))
            .unwrap_or_default();
        let mut argument = if self.query_mapping() {
            format!(", params={}", fw.local("query_params"))
        } else {
            String::new()
        };
        if let Some((part, filename)) = self.multipart {
            let blob = self.request.ok_or("missing multipart blob")?;
            argument.push_str(&format!(
                ", files={{{}: ({}, {body}, {})}}",
                literal(part),
                lookup(filename)?,
                literal(blob.media)
            ));
        } else if signature.is_some() {
            argument.push_str(&format!(", content={}", fw.fresh("_payload_bytes")));
        } else if self.request.is_some() {
            argument.push_str(&format!(", content={body}"));
        } else {
            argument.push_str(&self.json_argument(fw, &body, self.masked(v)));
        }
        let media = self
            .request
            .filter(|_| self.multipart.is_none())
            .map(|b| literal(b.media))
            .or_else(|| self.signature.map(|_| literal("application/json")));
        let blob_arg = if self.response.is_some() && !self.download() {
            format!(", blob_status={}", self.status)
        } else {
            String::new()
        };
        let iterator = fw.local(mode.iterator);
        let blob = self.response.map(|b| {
            let bytes = fw.local("bytes");
            if b.streaming {
                format!("{iterator}[{bytes}]")
            } else {
                bytes
            }
        });
        let models = self.response_models().map(|id| v.strategy.class(name(id)));
        let result_type = self.response_type(blob.into_iter().chain(models));
        let annotation = if self.download() {
            format!("{iterator}[{result_type}]")
        } else {
            result_type.clone()
        };
        let (path_lines, url_line) = self.path(fw);
        let verb = self.traits["smithy.api#http"]["method"]
            .as_str()
            .ok_or("missing HTTP method")?;
        Ok(Method {
            method: self.method.clone(),
            name_literal: literal(self.name),
            uri_literal: literal(self.uri),
            verb: literal(&verb.to_uppercase()),
            status: self.status,
            params: self.params(v, fw, mode, signature.as_deref()),
            documentation: self.traits["smithy.api#documentation"]
                .as_str()
                .map(|doc| doc.replace('\\', "\\\\").replace("\"\"\"", "\\\"\\\"\\\"")),
            annotation,
            result_type,
            signature,
            signature_label: self
                .signature
                .is_some_and(|s| self.uri.contains(&format!("{{{s}}}"))),
            blob: self.request.is_some(),
            body,
            needs_headers: self.auth || self.has(Binding::Header) || media.is_some(),
            media,
            omitted: first
                .filter(|m| m.defaulted)
                .map(|m| format!("b\"\" if {} is None else ", m.param))
                .unwrap_or_default(),
            optional_blob: self.request.is_some() && first.is_some_and(|m| !m.required),
            header_lines: self.headers(fw),
            path_lines,
            query_lines: self.query(v, fw, url_line),
            upload: self.upload(),
            download: self.download(),
            parses_response: self.parses_response(),
            multipart: self.multipart.is_some(),
            argument,
            blob_arg,
            // Legacy external pages still use the dynamic parser.
            cast: true,
        })
    }

    fn json_argument(&self, fw: &Framework, body: &str, masked: bool) -> String {
        let options = |value: &str| {
            let mut options = if masked {
                format!(
                    "by_alias=True, exclude={}({value})",
                    fw.fresh("_body_exclusions")
                )
            } else {
                "by_alias=True, exclude_none=True".to_owned()
            };
            if !self.traits["smithplates.codegen.http#omitUnset"].is_null() {
                options.push_str(", exclude_unset=True");
            }
            options
        };
        match self.body {
            Body::Empty => String::new(),
            Body::Document | Body::Nested => {
                let dump = format!("{body}.model_dump(mode=\"json\", {})", options(body));
                if self.body == Body::Nested && !self.members.iter().any(|m| m.required) {
                    format!(",\n            json={dump} if {body} is not None else None")
                } else {
                    format!(", json={dump}")
                }
            }
            Body::Members => {
                let members = self.bound(Binding::Payload).collect::<Vec<_>>();
                let value = if members.len() == 1 {
                    body.to_owned()
                } else {
                    let entries = members
                        .iter()
                        .map(|m| {
                            let entry = format!("{}: {}", literal(m.wire), m.param);
                            if m.defaulted {
                                format!("**({{{entry}}} if {} is not None else {{}})", m.param)
                            } else {
                                entry
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(",\n                    ");
                    format!("{{\n                    {entries}\n                }}")
                };
                format!(
                    ", json={}(\n                {value}, {}\n            )",
                    fw.fresh("_body_adapter"),
                    options(&value)
                )
            }
        }
    }

    fn headers(&self, fw: &Framework) -> String {
        let headers = fw.local("headers");
        if !self.auth && !self.has(Binding::Header) {
            return format!("        {headers}: dict[str, str] | None = None");
        }
        let mut lines = vec![format!("        {headers}: dict[str, str] = {{}}")];
        for m in self.bound(Binding::Header) {
            let param = &m.param;
            let pad = if m.required {
                ""
            } else {
                lines.push(format!("        if {param} is not None:"));
                "    "
            };
            lines.push(format!(
                "{pad}        {headers}[{}] = str({param})",
                literal(m.wire)
            ));
        }
        lines.join("\n")
    }

    fn path(&self, fw: &Framework) -> (String, String) {
        let mut path = self.uri.to_owned();
        let mut labels = Vec::new();
        for m in self.bound(Binding::Label) {
            let encoded = fw.local(&format!("_encoded_{}", m.param));
            let greedy = format!("{{{}+}}", m.key);
            let suffix = if path.contains(&greedy) {
                ", greedy=True"
            } else {
                ""
            };
            labels.push(format!(
                "        {encoded} = _encode_path_label({}{suffix})",
                m.param
            ));
            let value = format!("{{{encoded}}}");
            path = path
                .replace(&greedy, &value)
                .replace(&format!("{{{}}}", m.key), &value);
        }
        (
            labels.join("\n"),
            format!(
                "        {} = f{}",
                fw.local("request_url"),
                literal(&format!("{{self._base_url}}{path}"))
            ),
        )
    }

    fn query(&self, v: &View<'_>, fw: &Framework, url_line: String) -> String {
        if !self.builds_query() {
            return url_line;
        }
        let mapping = self.query_mapping();
        let params = fw.local("query_params");
        let mut lines = vec![if mapping {
            format!("        {params}: dict[str, list[str]] = {{}}")
        } else {
            format!("        {params}: list[tuple[str, str]] = []")
        }];
        for m in self.bound(Binding::Query) {
            let key = literal(m.wire);
            let param = &m.param;
            let list = v.shape(target(m.field))["type"] == "list";
            let timestamp = m.timestamp(v);
            let value = if list { "value" } else { param };
            let args = match timestamp {
                Some(t @ ("epoch-seconds" | "http-date")) => {
                    format!("{value}, timestamp_format=\"{t}\"")
                }
                _ => value.to_owned(),
            };
            let serialized = format!("_serialize_query_value({args})");
            let pad = if m.required {
                "        "
            } else {
                lines.push(format!("        if {param} is not None:"));
                "            "
            };
            if mapping {
                let values = if list {
                    format!("{serialized} for {value} in {param}")
                } else {
                    serialized
                };
                lines.push(format!("{pad}{params}[{key}] = [{values}]"));
            } else if list {
                lines.push(format!(
                    "{pad}{params}.extend(\n{pad}    ({key}, {serialized}) for value in {param}\n{pad})"
                ));
            } else {
                lines.push(format!(
                    "{pad}{params}.append(\n{pad}    ({key}, {serialized})\n{pad})"
                ));
            }
        }
        if self.auth {
            let auth = if mapping {
                let auth = fw.local("auth_params");
                lines.push(format!("        {auth}: list[tuple[str, str]] = []"));
                auth
            } else {
                params.clone()
            };
            lines.push(format!("        apply_operation_auth(\n            OPERATION_AUTH_BINDINGS[\"{}\"],\n            self._auth_provider,\n            {},\n            {auth},\n        )", self.method, fw.local("headers")));
            if mapping {
                let key = fw.local("auth_key");
                let item = fw.local("value");
                lines.push(format!("        for {key}, {item} in {auth}:\n            {params}.setdefault({key}, []).append({item})"));
            }
        }
        if mapping {
            lines.push(url_line);
        } else {
            let query = fw.local("query_string");
            let url = fw.local("request_url");
            lines.push(format!(
                "        {query} = urlencode({params}, quote_via=quote)"
            ));
            lines.push(url_line);
            lines.push(format!(
                "        if {query}:\n            {url} = f\"{{{url}}}?{{{query}}}\""
            ));
        }
        lines.join("\n")
    }
}
