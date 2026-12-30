use super::*;

struct Label<'a> {
    name: &'a str,
    argument: String,
    ty: String,
}

crate::expose!(Label<'_> { name, argument, ty });

struct Endpoint<'a> {
    name: &'a str,
    method: &'a str,
    path: String,
    auth: bool,
    optional: bool,
    authenticate: &'static str,
    labels: Vec<Label<'a>>,
    input: String,
    validated: String,
    output: String,
    keys: String,
    fields: Vec<String>,
    dispatch: String,
    args: Vec<String>,
}

crate::expose!(Endpoint<'_> {
    name, method, path, auth, optional, authenticate, labels, input, validated, output, keys,
    fields, dispatch, args,
});

#[derive(Template)]
#[template(path = "fastapi/websocket.py", escape = "none")]
struct WebSockets<'a> {
    s: &'a Service<'a>,
    fw: &'a Framework,
    ops: Vec<Endpoint<'a>>,
    imports: Vec<String>,
    auth: bool,
    inputs: bool,
    messages: bool,
    decimal: bool,
    datetime: bool,
    paths: bool,
    keys: bool,
    annotated: bool,
    field: bool,
    after: bool,
    configure: bool,
    extra: String,
    validation: bool,
    connection: &'static str,
    indent: &'static str,
}

crate::expose!(WebSockets<'_> {
    s, fw, ops, imports, auth, inputs, messages, decimal, datetime, paths, keys, annotated,
    field, after, configure, extra, validation, connection, indent,
});

fn input(v: &View<'_>, op: &Operation<'_>) -> String {
    match op.body {
        Body::Members => format!("{}InputMessage", v.strategy.base_class(name(op.id))),
        Body::Empty => String::new(),
        _ => op
            .document()
            .map(|(_, id)| v.strategy.class(name(id)))
            .unwrap_or_default(),
    }
}

fn message_field(val: &Validation<'_>, op: &Operation<'_>, m: &Member<'_>) -> String {
    let fw = &val.fw;
    let default = fw.default(val.v, m);
    let mut ty = val.ty(op, m).body_type(false, false);
    if !m.required && default.is_none() {
        ty.push_str(" | None");
    }
    let args = fw.field_args(m, &m.local, default.as_deref(), true);
    if !args.is_empty() {
        ty = format!(
            "{}[\n        {ty},\n        {}({args})\n    ]",
            fw.get("Annotated"),
            fw.get("Field")
        );
    }
    let presence = if m.required {
        "Required"
    } else {
        "NotRequired"
    };
    format!("{}: {presence}[{ty}]", m.local)
}

pub(super) fn render(
    v: &View<'_>,
    s: &Service<'_>,
    ops: &[Rc<Operation<'_>>],
    schema: &RequestSchema,
    programs: &mut Programs,
) -> Result<String, String> {
    let ws: Vec<_> = ops.iter().filter(|op| op.ws).collect();
    let mut reserved = Names::new();
    let mut shared = BTreeMap::new();
    for op in &ws {
        let message = input(v, op);
        if !message.is_empty() {
            reserved.insert(message);
        }
        if let Some(id) = op.output {
            reserved.insert(v.strategy.class(name(id)));
        }
        for m in op.parameters.iter().chain(op.flat()) {
            for id in referenced(v, m.id()) {
                let class = v.strategy.class(name(id));
                reserved.insert(class.clone());
                shared.insert(class, id);
            }
        }
    }
    let val = Validation::new(v, ops, Framework::new(reserved, false), schema);
    let fw = &val.fw;
    let mut imports = Vec::new();
    let mut import = |id: &str, request: bool| {
        let path = module(v, id);
        let class = v.strategy.class(name(id));
        imports.push(format!("from {path} import {class}"));
        if request && val.is_input(id) {
            imports.push(format!(
                "from {path} import {} as {}",
                val.export,
                fw.request(&class)
            ));
        }
    };
    let (connection, indent) = if s.otel.enabled {
        ("socket", "            ")
    } else {
        ("websocket", "        ")
    };
    let mut endpoints = Vec::new();
    let mut decimal = false;
    let mut datetime = false;
    for op in ws {
        let input = input(v, op);
        let validated = if let Some((_, id)) = op.document() {
            import(id, true);
            val.input_type(id)
        } else {
            input.clone()
        };
        let output = op
            .output
            .map(|id| {
                import(id, false);
                v.strategy.class(name(id))
            })
            .unwrap_or_default();
        let mut args = vec![connection.into()];
        if op.auth {
            args.push("auth=_AUTH_CONTEXT".into());
        }
        let names = op
            .parameters
            .iter()
            .map(|m| m.local.clone())
            .collect::<Names>();
        let mut labels = Vec::new();
        for m in op.parameters.iter().filter(|m| m.binding == Binding::Path) {
            let arg = if op.auth && m.local == "auth" {
                fresh("auth_label", &names)
            } else {
                m.local.clone()
            };
            let base = val.ty(op, m);
            let value = if base.kind() == "string" {
                m.local.clone()
            } else {
                format!("websocket.path_params[{}]", literal(&m.local))
            };
            let mut ty = base.request(false, true);
            let constraints = base.bounds(false);
            if !constraints.is_empty() {
                ty = format!(
                    "{}[{ty}, {}({})]",
                    fw.get("Annotated"),
                    fw.get("Path"),
                    constraints.join(", ")
                );
            }
            args.push(format!("{arg}={value}"));
            labels.push(Label {
                name: &m.local,
                argument: arg,
                ty,
            });
        }
        for m in op.parameters.iter().chain(op.flat()) {
            decimal |= contains_decimal(v, m.id(), false);
            datetime |= val.ty(op, m).shared().contains(&fw.get("datetime"));
        }
        let fields = op
            .flat()
            .iter()
            .map(|m| message_field(&val, op, m))
            .collect();
        let wire: BTreeSet<_> = op.flat().iter().map(|m| m.wire).collect();
        let keys = op
            .flat()
            .iter()
            .filter(|m| val.extra == "allow" && !wire.contains(m.local.as_str()))
            .map(|m| literal(&m.local))
            .collect::<Vec<_>>()
            .join(", ");
        let dispatch = if input.is_empty() {
            format!("{indent}    ")
        } else {
            args.push("message=message".into());
            if s.otel.enabled {
                format!("{indent}            ")
            } else {
                format!("{indent}        ")
            }
        };
        endpoints.push(Endpoint {
            name: name(op.id),
            method: &op.method,
            path: literal(&op.path),
            auth: op.auth,
            optional: op.optional_auth,
            authenticate: op.authenticate,
            labels,
            input,
            validated,
            output,
            keys,
            fields,
            dispatch,
            args,
        });
    }
    for id in shared.values() {
        import(id, true);
    }
    let annotations = endpoints
        .iter()
        .flat_map(|op| op.fields.iter().chain(op.labels.iter().map(|l| &l.ty)))
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let keys = endpoints.iter().any(|op| !op.keys.is_empty());
    let uses = |key: &str| annotations.contains(&format!("{}(", fw.get(key)));
    let page = WebSockets {
        s,
        fw,
        imports,
        auth: endpoints.iter().any(|op| op.auth),
        inputs: endpoints.iter().any(|op| !op.input.is_empty()),
        messages: endpoints.iter().any(|op| !op.fields.is_empty()),
        decimal,
        datetime,
        paths: uses("Path"),
        keys,
        annotated: keys || annotations.contains(&format!("{}[", fw.get("Annotated"))),
        field: uses("Field"),
        after: uses("AfterValidator"),
        configure: val.extra != "ignore",
        extra: literal(val.extra),
        validation: annotations.contains(&format!("{}.", fw.validation)),
        connection,
        indent,
        ops: endpoints,
    };
    programs.page(v, "fastapi/websocket.py", &page).map(text)
}
