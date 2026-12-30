use super::*;

pub(super) fn configures_auth(service: &Value) -> bool {
    [
        "smithy.api#httpBearerAuth",
        "smithy.api#httpApiKeyAuth",
        "smithplates.codegen.http#httpCookieAuth",
    ]
    .iter()
    .any(|key| has(service, key))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Binding {
    Header,
    Path,
    Query,
    Body,
}

pub(super) struct Member<'a> {
    pub raw: &'a str,
    pub local: String,
    pub wire: &'a str,
    pub field: &'a Value,
    pub binding: Binding,
    pub required: bool,
}

impl<'a> Member<'a> {
    fn new(v: &View<'_>, raw: &'a str, field: &'a Value) -> Self {
        let (binding, key) = if has(field, "smithy.api#httpLabel") {
            (Binding::Path, "")
        } else if has(field, "smithy.api#httpQuery") {
            (Binding::Query, "smithy.api#httpQuery")
        } else if has(field, "smithy.api#httpHeader") {
            (Binding::Header, "smithy.api#httpHeader")
        } else {
            (Binding::Body, "smithy.api#jsonName")
        };
        let wire = field["traits"][key]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(raw);
        Self {
            raw,
            local: v.strategy.member(raw),
            wire,
            field,
            binding,
            required: has(field, "smithy.api#required"),
        }
    }
    pub fn id(&self) -> &'a str {
        target(self.field)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Blob<'a> {
    pub media: &'a str,
    pub streaming: bool,
}

fn payload(shape: &Value) -> Option<&Value> {
    members(shape)
        .map(|(_, field)| field)
        .find(|field| has(field, "smithy.api#httpPayload"))
}

fn blob<'a>(shapes: &'a Value, container: &'a Value) -> Option<Blob<'a>> {
    let field = payload(container)?;
    let shape = &shapes[target(field)];
    if shape["type"] != "blob" && target(field) != "smithy.api#Blob" {
        return None;
    }
    let header = &container["traits"]["smithplates.codegen.http#httpStaticHeader"];
    let media = header["name"]
        .as_str()
        .filter(|k| k.eq_ignore_ascii_case("content-type"))
        .and_then(|_| header["value"].as_str())
        .or_else(|| shape["traits"]["smithy.api#mediaType"].as_str())
        .unwrap_or("application/octet-stream");
    Some(Blob {
        media,
        streaming: has(shape, "smithy.api#streaming"),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Body {
    Empty,
    Document,
    Nested,
    Members,
}

pub(super) struct Operation<'a> {
    pub id: &'a str,
    pub tag: &'a str,
    pub ws: bool,
    pub method: String,
    pub verb: String,
    pub path: String,
    pub documentation: Option<&'a str>,
    pub input: &'a str,
    pub input_name: String,
    pub parameters: Vec<Member<'a>>,
    pub body: Body,
    pub fields: Vec<Member<'a>>,
    pub request_blob: Option<Blob<'a>>,
    pub signature: Option<&'a str>,
    pub output: Option<&'a str>,
    pub response_blob: Option<Blob<'a>>,
    pub status: u64,
    pub errors: Vec<ServiceError<'a>>,
    pub auth: bool,
    pub optional_auth: bool,
    pub authenticate: &'static str,
    pub auth_name: String,
}

impl<'a> Operation<'a> {
    pub fn new(v: &View<'_>, shapes: &'a Value, id: &'a str, otel: bool) -> Result<Self, String> {
        let op = &shapes[id];
        let service = v.shape(v.service);
        let traits = &op["traits"];
        let http = &traits["smithy.api#http"];
        let ws = has(op, "smithplates.codegen.http#websocket");
        let mut path = http["uri"]
            .as_str()
            .ok_or_else(|| format!("{id}: expected @http URI"))?
            .to_owned();
        let tag = traits["smithy.api#tags"][0]
            .as_str()
            .ok_or_else(|| format!("{id}: expected route tag"))?;
        let method = v.strategy.function(name(id));
        let input = target(&op["input"]);
        let shape = &shapes[input];
        let mut input_name = v.strategy.member(name(input));
        let (mut parameters, mut fields): (Vec<_>, Vec<_>) = members(shape)
            .filter(|_| shape["type"] == "structure")
            .map(|(raw, field)| Member::new(v, raw, field))
            .partition(|m| m.binding != Binding::Body);
        parameters.sort_by_key(|m| {
            (
                m.binding,
                path.find(&format!("{{{}}}", m.raw)).unwrap_or(usize::MAX),
            )
        });
        let request_blob = blob(shapes, shape);
        let signature =
            payload(shape).and_then(|f| f["traits"]["smithplates.codegen.http#signedBy"].as_str());
        if let Some(key) = signature {
            let Some(signer) = parameters.iter().find(|m| m.raw == key) else {
                return Err(format!("{id}: missing signature parameter {key}"));
            };
            if ws
                || !signer.required
                || fields.len() != 1
                || !fields[0].required
                || request_blob.is_some_and(|b| b.streaming)
                || v.shape(signer.id())["type"] != "string"
            {
                return Err(format!("{id}: invalid @signedBy payload or signature"));
            }
        }
        let body = if ws && parameters.is_empty() && input != "smithy.api#Unit" && fields.is_empty()
        {
            Body::Document
        } else if fields.is_empty() {
            Body::Empty
        } else if !parameters.is_empty() || request_blob.is_some() {
            Body::Members
        } else if fields.len() == 1 && has(fields[0].field, "smithy.api#nestedProperties") {
            Body::Nested
        } else {
            Body::Document
        };
        let out = target(&op["output"]);
        let container = &shapes[out];
        let response_blob = blob(shapes, container);
        let output = if out == "smithy.api#Unit" {
            None
        } else if !ws && !members(container).any(|(_, f)| has(f, "smithy.api#httpHeader")) {
            Some(payload(container).map(target).unwrap_or(out))
        } else {
            Some(out)
        };
        let schemes = traits["smithy.api#auth"]
            .as_array()
            .or_else(|| service["traits"]["smithy.api#auth"].as_array());
        let auth = schemes.map_or_else(
            || configures_auth(service),
            |ids| ids.iter().any(|s| s != "smithy.api#noAuth"),
        );
        let optional_auth = auth
            && (has(op, "smithy.api#optionalAuth")
                || schemes.is_some_and(|ids| ids.iter().any(|s| s == "smithy.api#noAuth")));
        let authenticate = if optional_auth {
            "authenticate_optional_request"
        } else {
            "authenticate_required_request"
        };
        // Flattened arguments use the same aliases on the server and client.
        if !ws {
            let mut taken: Names = parameters
                .iter()
                .chain(&fields)
                .map(|m| m.local.clone())
                .collect();
            taken.insert(method.clone());
            if body == Body::Document {
                taken.insert(input_name.clone());
            }
            let bound = |kind| parameters.iter().any(|m| m.binding == kind);
            let mut runtime = BTreeSet::from([
                "self",
                if response_blob.is_some() {
                    "bytes"
                } else {
                    "dispatch_api_response"
                },
            ]);
            if bound(Binding::Header) {
                runtime.insert("str");
            }
            if bound(Binding::Path) {
                runtime.insert("_encode_path_label");
            }
            if bound(Binding::Query) {
                runtime.insert("_serialize_query_value");
            }
            if bound(Binding::Query) || auth {
                if request_blob.is_some() || response_blob.is_some() || signature.is_some() {
                    runtime.insert("tuple");
                }
                if !parameters
                    .iter()
                    .any(|m| m.binding == Binding::Query && Some(m.raw) == signature)
                {
                    runtime.extend(["quote", "urlencode"]);
                }
            }
            if auth {
                runtime.extend(["apply_operation_auth", "get_auth_verifier", authenticate]);
            }
            if otel {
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
            for local in parameters
                .iter_mut()
                .chain(&mut fields)
                .map(|m| &mut m.local)
                .chain(std::iter::once(&mut input_name))
            {
                if runtime.contains(local.as_str()) {
                    *local = fresh(local, &taken);
                }
            }
        }
        for m in parameters.iter().filter(|m| m.binding == Binding::Path) {
            path = if ws {
                path.replace(&format!("{{{}}}", m.raw), &format!("{{{}}}", m.local))
            } else {
                path.replace(&format!("{{{}+}}", m.raw), &format!("{{{}:path}}", m.raw))
            };
        }
        let mut auth_reserved: Names = parameters.iter().map(|m| m.local.clone()).collect();
        if matches!(body, Body::Nested | Body::Document) {
            auth_reserved.insert(input_name.clone());
        }
        if matches!(body, Body::Nested | Body::Members) {
            auth_reserved.extend(fields.iter().map(|m| m.local.clone()));
        }
        Ok(Self {
            id,
            tag,
            ws,
            method,
            verb: http["method"]
                .as_str()
                .ok_or_else(|| format!("{id}: missing @http method"))?
                .to_lowercase(),
            path,
            documentation: traits["smithy.api#documentation"].as_str(),
            input,
            input_name,
            parameters,
            fields,
            body,
            request_blob,
            signature,
            output,
            response_blob,
            status: http["code"].as_u64().unwrap_or(200),
            errors: errors(v, op)?,
            auth,
            optional_auth,
            authenticate,
            auth_name: fresh("auth", &auth_reserved),
        })
    }
    pub fn signed_json(&self) -> bool {
        self.signature.is_some() && self.request_blob.is_none()
    }
    pub fn manual(&self) -> bool {
        self.signature.is_some() || self.request_blob.is_some()
    }
    pub fn streaming(&self) -> bool {
        self.request_blob.is_some_and(|b| b.streaming)
    }
    pub fn flat(&self) -> &[Member<'a>] {
        if self.body == Body::Members {
            &self.fields
        } else {
            &[]
        }
    }
    pub fn document(&self) -> Option<(&str, &'a str)> {
        match self.body {
            Body::Document => Some((&self.input_name, self.input)),
            Body::Nested => Some((&self.fields[0].local, self.fields[0].id())),
            _ => None,
        }
    }
}
