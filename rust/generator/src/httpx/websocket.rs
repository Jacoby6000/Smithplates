use super::bindings::{Binding, Body, Types};
use super::*;

struct MessageField {
    name: String,
    presence: &'static str,
    annotation: String,
}

crate::expose!(MessageField {
    name,
    presence,
    annotation
});

struct Connection {
    method: String,
    labels: Vec<String>,
    name_literal: String,
    path_literal: String,
    connect_path: String,
    auth: bool,
    connection: String,
    input: String,
    output: String,
    members: Vec<MessageField>,
}

crate::expose!(Connection {
    method,
    labels,
    name_literal,
    path_literal,
    connect_path,
    auth,
    connection,
    input,
    output,
    members,
});

#[derive(Template)]
#[template(path = "httpx/websocket_client.txt", escape = "none")]
pub(super) struct Websocket<'a> {
    common: &'a Common<'a>,
    fw: Framework,
    ops: Vec<Connection>,
    imports: Vec<Import>,
    auth: String,
    socket_type: &'static str,
    needs_json: bool,
    datetime: bool,
    decimal: bool,
    path_labels: bool,
    has_output: bool,
    has_auth: bool,
    member_messages: bool,
    aliased: bool,
}

crate::expose!(Websocket<'_> {
    common, fw, ops, imports, auth, socket_type, needs_json, datetime, decimal, path_labels,
    has_output, has_auth, member_messages, aliased,
});

pub(super) fn client<'a>(
    v: &View<'_>,
    common: &'a Common<'_>,
    operations: &[Rc<Operation<'_>>],
) -> Websocket<'a> {
    let sockets = operations.iter().filter(|op| op.ws);
    let mut imports = Vec::new();
    let mut types = Types::default();
    let mut fw = Framework::default();
    let mut ops = Vec::new();
    for op in sockets.clone() {
        let class = v.strategy.base_class(op.name);
        let input = match op.body {
            Body::Document => Some(op.input),
            Body::Nested => Some(target(op.members[0].field)),
            _ => None,
        };
        imports.extend(
            input
                .into_iter()
                .chain(op.output)
                .map(|id| Import::new(v, id)),
        );
        let input = if op.body == Body::Members {
            for m in op.bound(Binding::Payload) {
                types.add(v, m, true);
            }
            format!("{class}InputMessage")
        } else {
            input
                .map(|id| v.strategy.class(name(id)))
                .unwrap_or_default()
        };
        fw.reserved.insert(input.clone());
        let mut path = op.uri.to_owned();
        let mut connect_path = op.uri.replace('\'', "\\'");
        let mut labels = Vec::new();
        for label in op.bound(Binding::Label) {
            let param = &label.param;
            let key = format!("{{{}}}", label.key);
            let greedy = format!("{{{}+}}", label.key);
            path = path.replace(&key, &format!("{{{param}}}"));
            connect_path = connect_path
                .replace(&key, &format!("{{quote(str({param}), safe=\"\")}}"))
                .replace(&greedy, &format!("{{quote(str({param}), safe=\"/\")}}"));
            labels.push(param.clone());
            fw.reserved.insert(name(target(label.field)).to_owned());
        }
        if op.auth {
            connect_path = connect_path.replace("{quote(", "'\n            f'{quote(");
        }
        ops.push(Connection {
            method: op.method.clone(),
            labels,
            name_literal: literal(op.name),
            path_literal: literal(&path),
            connect_path,
            auth: op.auth,
            connection: format!("{class}Connection"),
            input,
            output: op
                .output
                .map(|id| v.strategy.class(name(id)))
                .unwrap_or_default(),
            members: Vec::new(),
        });
    }
    imports.extend(types.imports);
    fw.reserved
        .extend(imports.iter().map(|m| m.class_name.clone()));
    let mut aliased = false;
    for (op, connection) in sockets.zip(&mut ops) {
        if op.body != Body::Members {
            continue;
        }
        for m in op.bound(Binding::Payload) {
            let mut annotation = m.annotation(v, &fw);
            if m.param != m.wire {
                aliased = true;
                annotation = format!(
                    "{}[\n        {annotation},\n        {}(alias={})\n    ]",
                    fw.local("Annotated"),
                    fw.local("Field"),
                    literal(m.wire)
                );
            }
            connection.members.push(MessageField {
                name: m.param.clone(),
                presence: if m.required {
                    "Required"
                } else {
                    "NotRequired"
                },
                annotation,
            });
        }
    }
    let member_messages = ops.iter().any(|op| !op.members.is_empty());
    let has_output = ops.iter().any(|op| !op.output.is_empty());
    Websocket {
        common,
        auth: fw.fresh("_AUTH"),
        fw,
        imports,
        socket_type: if common.telemetry.enabled {
            "_otel_websocket._Client"
        } else {
            "Any"
        },
        needs_json: !common.telemetry.enabled && (has_output || member_messages),
        datetime: types.datetime,
        decimal: types.decimal,
        path_labels: ops.iter().any(|op| !op.labels.is_empty()),
        has_auth: ops.iter().any(|op| op.auth),
        has_output,
        member_messages,
        aliased,
        ops,
    }
}
