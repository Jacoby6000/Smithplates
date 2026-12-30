use super::*;

struct Import<'a> {
    name: &'a str,
    module: String,
    request: bool,
}

crate::expose!(Import<'_> { name, module, request });

struct Method<'a> {
    name: &'a str,
    params: Vec<String>,
    result: String,
    doc: String,
}

crate::expose!(Method<'_> { name, params, result, doc });

#[derive(Template)]
#[template(path = "fastapi/protocol.py", escape = "none")]
struct Protocol<'a> {
    s: &'a Service<'a>,
    group: &'a Group,
    fw: &'a Framework,
    imports: Vec<Import<'a>>,
    methods: Vec<Method<'a>>,
    streams: bool,
    decimal: bool,
    datetime: bool,
    auth: bool,
}

crate::expose!(Protocol<'_> { s, group, fw, imports, methods, streams, decimal, datetime, auth });

fn method<'a>(val: &Validation<'_>, op: &'a Operation<'_>, native: bool) -> Method<'a> {
    let fw = &val.fw;
    let stream = format!("{}[{}]", fw.get("AsyncIterable"), fw.builtin("bytes"));
    let mut params = vec![];
    if op.auth {
        let suffix = if op.optional_auth { " | None" } else { "" };
        params.push(format!("{}: AuthContext{suffix}", op.auth_name));
    }
    for m in op.parameters.iter().chain(op.flat()) {
        let ty = if m.binding == Binding::Body && op.streaming() {
            stream.clone()
        } else {
            val.ty(op, m).shared()
        };
        let suffix = if m.required || fw.default(val.v, m).is_some() {
            ""
        } else {
            " | None"
        };
        params.push(format!("{}: {ty}{suffix}", m.local));
    }
    if op.document().is_some() {
        params.push(format!(
            "{}: {}",
            op.input_name,
            val.v.strategy.class(name(op.input))
        ));
    }
    let mut results = vec![];
    if let Some(id) = op.output {
        results.push(match op.response_blob {
            Some(b) if b.streaming => stream,
            Some(_) => fw.builtin("bytes"),
            None => val.v.strategy.class(name(id)),
        });
    }
    for error in &op.errors {
        if !results.contains(&error.class) {
            results.push(error.class.clone());
        }
    }
    if op.output.is_none() {
        results.push("None".into());
    }
    if native {
        results.push(fw.get("Response"));
    }
    Method {
        name: &op.method,
        params,
        result: results.join(" | "),
        doc: op.documentation.map_or_else(|| "...".into(), docstring),
    }
}

fn parameter(val: &Validation<'_>, op: &Operation<'_>, m: &Member<'_>) -> String {
    let fw = &val.fw;
    let default = fw.default(val.v, m);
    let required = m.required || default.is_some();
    let body = m.binding == Binding::Body;
    let ty = val.ty(op, m);
    let bound = !ty.enum_pattern();
    let mut annotation = if body {
        ty.body_type(bound, false)
    } else {
        ty.request(false, bound)
    };
    if !required {
        annotation.push_str(" | None");
    }
    let factory = match m.binding {
        Binding::Header => "Header",
        Binding::Query => "Query",
        Binding::Path => "Path",
        Binding::Body => "Body",
    };
    let mut args = vec![];
    let suffix = if let Some(factory) = default.as_deref().and_then(|value| fw.factory(value)) {
        args.push(factory);
        String::new()
    } else if let Some(value) = default {
        format!(" = {value}")
    } else if required {
        String::new()
    } else {
        " = None".into()
    };
    if !body && (m.binding != Binding::Path || m.local != m.raw) {
        args.push(format!("alias={}", literal(m.wire)));
    }
    if bound {
        args.extend(ty.bounds(body));
    }
    let binding = format!("{}({})", fw.get(factory), args.join(", "));
    let prefix = format!("{}: {}[", m.local, fw.get("Annotated"));
    let line = format!("{prefix}{annotation}, {binding}]{suffix}");
    if line.encode_utf16().count() <= 112 {
        line
    } else {
        format!("{prefix}\n        {annotation},\n        {binding}\n    ]{suffix}")
    }
}

fn call(op: &Operation<'_>, val: &Validation<'_>, group: &Group) -> String {
    let fw = &val.fw;
    let mut args = vec![];
    if op.auth {
        args.push(format!("{0}={0}", op.auth_name));
    }
    for m in &op.parameters {
        args.push(format!("{0}={0}", m.local));
    }
    match op.body {
        Body::Empty => {}
        Body::Document => args.push(format!("{0}={0}", op.input_name)),
        Body::Nested => {
            let m = &op.fields[0];
            args.push(format!(
                "{}={}(\n                **{{{}: {}}}\n            )",
                op.input_name,
                val.v.strategy.class(name(op.input)),
                Value::from(m.wire),
                m.local
            ));
        }
        Body::Members => {
            for m in &op.fields {
                let value = if op.fields.len() > 1 {
                    format!("{}.field_{}", fw.alias("_body"), m.raw)
                } else {
                    m.local.clone()
                };
                args.push(format!("{}={value}", m.local));
            }
        }
    }
    let arguments = if args.len() <= 2 {
        args.join(", ")
    } else {
        format!("\n            {},\n        ", args.join(",\n            "))
    };
    format!(
        "await {}.{}.{}({arguments})",
        fw.get("services"),
        group.module,
        op.method
    )
}

struct Adapter {
    name: String,
    shared: String,
    schema: String,
}

crate::expose!(Adapter {
    name,
    shared,
    schema
});

struct Route<'a> {
    name: &'a str,
    namespace: &'a str,
    method: &'a str,
    verb: &'a str,
    path: &'a str,
    params: Vec<String>,
    fields: Vec<String>,
    payload: String,
    adapters: Vec<Adapter>,
    manual: bool,
    signed: bool,
    signature: String,
    signature_schema: String,
    signature_adapter: String,
    key: String,
    location: &'static str,
    values: String,
    auth: bool,
    auth_name: &'a str,
    authenticate: &'static str,
    indent: &'static str,
    required: &'static str,
    blob: bool,
    media: String,
    adapter: String,
    document: bool,
    text: bool,
    streaming: bool,
    optional_blob: bool,
    limits: String,
    target: String,
    default: String,
    value: String,
    default_body: bool,
    response_blob: bool,
    response_media: String,
    response: String,
    status: u64,
    statuses: BTreeSet<u64>,
    call: String,
    result: String,
}

crate::expose!(Route<'_> {
    name, namespace, method, verb, path, params, fields, payload, adapters, manual, signed,
    signature, signature_schema, signature_adapter, key, location, values, auth, auth_name,
    authenticate, indent, required, blob, media, adapter, document, text, streaming,
    optional_blob, limits, target, default, value, default_body, response_blob, response_media,
    response, status, statuses, call, result,
});

impl<'a> Route<'a> {
    fn new(
        val: &Validation<'_>,
        op: &'a Operation<'_>,
        group: &Group,
        otel: &Telemetry,
    ) -> Result<Self, String> {
        let fw = &val.fw;
        let v = val.v;
        let mut params: Vec<_> = op
            .parameters
            .iter()
            .filter(|m| Some(m.raw) != op.signature)
            .map(|m| parameter(val, op, m))
            .collect();
        let mut fields = vec![];
        let mut payload = String::new();
        let mut adapters = vec![];
        let mut adapter = String::new();
        let mut document = false;
        let mut text = false;
        let mut decimal = false;
        let mut target = String::new();
        let mut limits = String::new();
        let mut default = String::new();
        let required = op
            .fields
            .iter()
            .any(|m| m.required && fw.default(v, m).is_none());
        let body_param = |local: &str, ty: &str| {
            let arg = if required {
                "...".into()
            } else {
                format!("default_factory={ty}")
            };
            format!("{local}: {ty} = {}({arg})", fw.get("Body"))
        };
        let mut default_body = false;
        if op.manual() {
            let [m] = op.flat() else {
                return Err(format!("{}: expected a single payload", op.id));
            };
            target = m.local.clone();
            default = fw.default(v, m).unwrap_or_default();
            if op.signed_json()
                && default.is_empty()
                && !m.field["traits"]["smithy.api#default"].is_null()
            {
                return Err(format!(
                    "{}: unsupported @default on @signedBy payload {}",
                    op.id, m.raw
                ));
            }
            let ty = val.ty(op, m);
            if op.streaming() {
                limits = ty.bounds(false).join(", ");
            } else {
                adapter = fw.alias(&format!("_{}_body_adapter", op.method));
                adapters.push(Adapter {
                    name: adapter.clone(),
                    shared: ty.shared(),
                    schema: ty.body_type(false, false),
                });
                document = ty.kind() == "document";
                text = ty.kind() == "string";
                decimal = contains_decimal(v, m.id(), true);
            }
        } else if let Some((local, id)) = op.document() {
            let ty = val.input_type(id);
            if op.body == Body::Nested && !required {
                params.push(format!("{local}: {ty} | None = {}(None)", fw.get("Body")));
            } else {
                default_body = !required;
                params.push(body_param(local, &ty));
            }
        } else if let [m] = op.flat() {
            default_body = fw.default(v, m).is_some();
            params.push(parameter(val, op, m));
        } else if !op.flat().is_empty() {
            default_body = !required;
            let mut taken = fw.reserved.clone();
            taken.extend(fw.inputs.values().cloned());
            payload = fresh(
                &format!("_{}Body", v.strategy.base_class(name(op.id))),
                &taken,
            );
            for m in op.flat() {
                let default = fw.default(v, m);
                let field = format!("field_{}", m.raw);
                let ty = val
                    .ty(op, m)
                    .body_type(false, !m.required && default.is_none());
                let args = fw.field_args(m, &field, default.as_deref(), false);
                let prefix = format!("{field}: {ty} = {}(", fw.get("Field"));
                fields.push(if prefix.len() + args.len() <= 115 {
                    format!("{prefix}{args})")
                } else {
                    format!("{prefix}\n        {args}\n    )")
                });
            }
            params.push(body_param(&fw.alias("_body"), &payload));
        }
        let mut signature = String::new();
        let mut signature_schema = r#"{"type": "string"}"#.to_owned();
        let mut signature_adapter = String::new();
        let mut key = String::new();
        let mut location = "";
        let mut values = String::new();
        if let Some(m) = op.parameters.iter().find(|m| Some(m.raw) == op.signature) {
            signature = m.local.clone();
            key = literal(m.wire);
            let request = fw.get("request");
            (location, values) = match m.binding {
                Binding::Path => ("path", format!("[{request}.path_params[{key}]]")),
                Binding::Header => ("header", format!("{request}.headers.getlist({key})")),
                Binding::Query => ("query", format!("{request}.query_params.getlist({key})")),
                Binding::Body => return Err("Signature cannot be in the body".into()),
            };
            let schema = val.ty(op, m).request(false, false);
            let shared = fw.get("str");
            if schema != shared {
                signature_adapter = fw.alias(&format!("_{}_signature_adapter", op.method));
                signature_schema = format!("{signature_adapter}.json_schema()");
                adapters.push(Adapter {
                    name: signature_adapter.clone(),
                    shared,
                    schema,
                });
            }
        }
        let raw = fw.alias("_raw_body");
        let value = if op.request_blob.is_some() {
            raw
        } else {
            format!(
                "{}({raw}{})",
                fw.get("decode_signed_json"),
                if decimal { ", decimal=True" } else { "" }
            )
        };
        let response = if op.response_blob.is_some() {
            fw.get("Response")
        } else {
            op.output
                .map_or_else(|| "None".into(), |id| v.strategy.class(name(id)))
        };
        let call = call(op, val, group);
        let result = if otel.traces {
            "_otel_result".into()
        } else {
            call.clone()
        };
        Ok(Self {
            name: name(op.id),
            namespace: namespace(op.id),
            method: &op.method,
            verb: &op.verb,
            path: &op.path,
            params,
            fields,
            payload,
            adapters,
            manual: op.manual(),
            signed: op.signature.is_some(),
            signature,
            signature_schema,
            signature_adapter,
            key,
            location,
            values,
            auth: op.auth,
            auth_name: &op.auth_name,
            authenticate: op.authenticate,
            indent: if otel.enabled { "        " } else { "    " },
            required: boolean(required),
            blob: op.request_blob.is_some(),
            media: op
                .request_blob
                .map(|b| literal(b.media))
                .unwrap_or_default(),
            adapter,
            document,
            text,
            streaming: op.streaming(),
            optional_blob: op.request_blob.is_some() && !required,
            limits,
            target,
            default,
            value,
            default_body,
            response_blob: op.response_blob.is_some(),
            response_media: op
                .response_blob
                .map(|b| literal(b.media))
                .unwrap_or_default(),
            response,
            status: op.status,
            statuses: std::iter::once(op.status)
                .chain(op.errors.iter().map(|e| e.status))
                .collect(),
            call,
            result,
        })
    }
}

#[derive(Template)]
#[template(path = "fastapi/routes.py", escape = "none")]
struct Routes<'a> {
    s: &'a Service<'a>,
    group: &'a Group,
    fw: &'a Framework,
    imports: Vec<Import<'a>>,
    operations: Vec<Route<'a>>,
    raw: String,
    extra: String,
    export: &'a str,
    payloads: bool,
    adapters: bool,
    after: bool,
    decimal: bool,
    body: bool,
    request: bool,
    blobs: bool,
    exceptions: bool,
    headers: bool,
    paths: bool,
    queries: bool,
    datetime: bool,
    limits: bool,
    optional_streams: bool,
    dispatch: bool,
    signed: bool,
    signed_json: bool,
    unsigned: bool,
    auth: bool,
    defaults: bool,
    validation: bool,
}

crate::expose!(Routes<'_> {
    s, group, fw, imports, operations, raw, extra, export, payloads, adapters, after, decimal,
    body, request, blobs, exceptions, headers, paths, queries, datetime, limits, optional_streams,
    dispatch, signed, signed_json, unsigned, auth, defaults, validation,
});

pub(super) fn render(
    v: &View<'_>,
    s: &Service<'_>,
    ops: &[Rc<Operation<'_>>],
    schema: &RequestSchema,
    programs: &mut Programs,
) -> Result<String, String> {
    let group = Group::new(v, v.tag.ok_or("Missing FastAPI route tag")?);
    let rest: Vec<_> = ops.iter().filter(|op| !op.ws).collect();
    let mut ids = BTreeMap::new();
    let mut reserved = Names::new();
    for op in &rest {
        reserved.insert(op.method.clone());
        reserved.extend(
            op.parameters
                .iter()
                .chain(&op.fields)
                .map(|m| m.local.clone()),
        );
        if let Some((param, _)) = op.document() {
            reserved.insert(param.into());
            ids.insert(v.strategy.class(name(op.input)), op.input);
        }
        for m in op.parameters.iter().chain(&op.fields) {
            for id in referenced(v, m.id()) {
                ids.insert(v.strategy.class(name(id)), id);
            }
        }
        if let Some(id) = op.output
            && op.response_blob.is_none()
        {
            ids.insert(v.strategy.class(name(id)), id);
        }
        for e in &op.errors {
            ids.insert(e.class.clone(), e.id);
        }
    }
    reserved.extend(ids.keys().cloned());
    let val = Validation::new(v, ops, Framework::new(reserved, true), schema);
    let fw = &val.fw;
    let imports = |symbols: &Names| {
        ids.iter()
            .map(|(name, &id)| Import {
                name,
                module: module(v, id),
                request: val.is_input(id) && symbols.contains(&fw.request(name)),
            })
            .collect()
    };
    let decimal = rest.iter().any(|op| {
        op.parameters
            .iter()
            .chain(op.flat())
            .any(|m| contains_decimal(v, m.id(), false))
    });
    let datetime = rest.iter().any(|op| {
        op.parameters
            .iter()
            .chain(&op.fields)
            .any(|m| val.ty(op, m).shared().contains(&fw.get("datetime")))
    });
    let auth = rest.iter().any(|op| op.auth);
    if v.template == "fastapi/route_group_protocol.ssp" {
        let methods = rest.iter().map(|op| method(&val, op, s.native)).collect();
        let streams = rest
            .iter()
            .any(|op| op.streaming() || op.response_blob.is_some_and(|b| b.streaming));
        let page = Protocol {
            s,
            group: &group,
            fw,
            imports: imports(&Names::new()),
            methods,
            streams,
            decimal,
            datetime,
            auth,
        };
        return programs.page(v, "fastapi/protocol.py", &page).map(text);
    }
    let operations = rest
        .iter()
        .map(|op| Route::new(&val, op, &group, &s.otel))
        .collect::<Result<Vec<_>, _>>()?;
    let rendered = operations
        .iter()
        .flat_map(|r| {
            r.params
                .iter()
                .chain(&r.fields)
                .chain(r.adapters.iter().map(|a| &a.schema))
        })
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let symbols = rendered
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_owned)
        .collect();
    let bound = |kind| {
        ops.iter()
            .any(|op| op.parameters.iter().any(|m| m.binding == kind))
    };
    let limits = operations.iter().any(|op| !op.limits.is_empty());
    let blobs = operations.iter().any(|op| op.response_blob);
    let page = Routes {
        s,
        group: &group,
        fw,
        imports: imports(&symbols),
        raw: fw.alias("_raw_body"),
        extra: literal(val.extra),
        export: val.export,
        payloads: operations.iter().any(|op| !op.fields.is_empty()),
        adapters: operations.iter().any(|op| !op.adapters.is_empty()),
        after: rendered.contains(&format!("{}(", fw.get("AfterValidator"))),
        decimal,
        body: ops.iter().any(|op| op.body != Body::Empty),
        request: auth || operations.iter().any(|op| op.manual),
        blobs,
        exceptions: limits || operations.iter().any(|op| !op.signature_adapter.is_empty()),
        headers: bound(Binding::Header),
        paths: bound(Binding::Path),
        queries: bound(Binding::Query),
        datetime,
        limits,
        optional_streams: operations.iter().any(|op| op.optional_blob && op.streaming),
        dispatch: !blobs || operations.iter().any(|op| !op.response_blob),
        signed: operations.iter().any(|op| op.signed),
        signed_json: rest.iter().any(|op| op.signed_json()),
        unsigned: operations
            .iter()
            .any(|op| op.blob && !op.signed && !op.streaming),
        auth,
        defaults: operations.iter().any(|op| op.default_body),
        validation: rendered.contains(&format!("{}.", fw.validation)),
        operations,
    };
    programs.page(v, "fastapi/routes.py", &page).map(text)
}
