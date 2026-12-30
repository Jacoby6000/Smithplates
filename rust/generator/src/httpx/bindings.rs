use super::{Framework, Import, Value, View, name};
use std::cell::OnceCell;
use std::collections::BTreeSet;

const UNIT: &str = "smithy.api#Unit";

pub(super) fn target(field: &Value) -> &str {
    field["target"].as_str().unwrap_or(UNIT)
}

fn timestamp_format<'a>(member: &'a Value, shape: &'a Value) -> Option<&'a str> {
    member["traits"]["smithy.api#timestampFormat"]
        .as_str()
        .or_else(|| shape["traits"]["smithy.api#timestampFormat"].as_str())
}

pub(super) fn fields(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, f)| (k.as_str(), f))
}

pub(super) fn json_name<'a>(key: &'a str, field: &'a Value) -> &'a str {
    field["traits"]["smithy.api#jsonName"]
        .as_str()
        .unwrap_or(key)
}

fn payload(shape: &Value) -> Option<&Value> {
    fields(shape)
        .map(|(_, f)| f)
        .find(|f| !f["traits"]["smithy.api#httpPayload"].is_null())
}

#[derive(Clone, Copy)]
pub(super) struct Blob<'a> {
    pub media: &'a str,
    pub streaming: bool,
}

fn blob<'a>(shapes: &'a Value, shape: &Value) -> Option<Blob<'a>> {
    let id = target(payload(shape)?);
    let shape = &shapes[id];
    (shape["type"] == "blob" || id == "smithy.api#Blob").then(|| Blob {
        media: shape["traits"]["smithy.api#mediaType"]
            .as_str()
            .unwrap_or("application/octet-stream"),
        streaming: !shape["traits"]["smithy.api#streaming"].is_null(),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Body {
    Empty,
    Document,
    Nested,
    Members,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Binding {
    Header,
    Label,
    Query,
    Payload,
}

#[derive(Clone)]
pub(super) struct Member<'a> {
    pub key: &'a str,
    pub field: &'a Value,
    pub binding: Binding,
    pub wire: &'a str,
    pub required: bool,
    pub defaulted: bool,
    pub param: String,
}

impl<'a> Member<'a> {
    fn new(v: &View<'_>, key: &'a str, field: &'a Value) -> Result<Self, String> {
        let traits = &field["traits"];
        let (binding, wire) = if !traits["smithy.api#httpLabel"].is_null() {
            (Binding::Label, key)
        } else if let Some(query) = traits["smithy.api#httpQuery"].as_str() {
            (Binding::Query, if query.is_empty() { key } else { query })
        } else if let Some(header) = traits["smithy.api#httpHeader"].as_str() {
            (
                Binding::Header,
                if header.is_empty() { key } else { header },
            )
        } else {
            (Binding::Payload, json_name(key, field))
        };
        let base = v.shape(target(field));
        let default = &traits["smithy.api#default"];
        let defaulted = binding != Binding::Label
            && !default.is_null()
            && match base["type"].as_str() {
                Some("enum" | "intEnum") => fields(base).any(|(n, f)| {
                    let val = &f["traits"]["smithy.api#enumValue"];
                    val == default || (val.is_null() && default == n)
                }),
                Some("boolean") => default.is_boolean(),
                Some("string") => default.is_string(),
                Some(
                    "byte" | "short" | "integer" | "long" | "bigInteger" | "float" | "double"
                    | "bigDecimal",
                ) => default.is_number(),
                Some("list") => default.as_array().is_some_and(Vec::is_empty),
                Some("map") => default.as_object().is_some_and(serde_json::Map::is_empty),
                _ => false,
            };
        if !traits["smithplates.codegen.http#signedBy"].is_null()
            && !default.is_null()
            && !defaulted
        {
            return Err(format!("unsupported @default on @signedBy payload '{key}'"));
        }
        Ok(Self {
            key,
            field,
            binding,
            wire,
            defaulted,
            required: !traits["smithy.api#required"].is_null() && !defaulted,
            param: v.strategy.member(key),
        })
    }

    pub fn timestamp<'v>(&'v self, v: &'v View<'_>) -> Option<&'v str> {
        let shape = v.shape(target(self.field));
        if shape["type"] == "list" {
            let member = &shape["member"];
            let element = v.shape(target(member));
            if element["type"] != "timestamp" {
                return None;
            }
            if self.binding == Binding::Query
                && let Some(format) = timestamp_format(member, element)
            {
                return Some(format);
            }
            // Older projections placed the format on the outer query member.
        } else if shape["type"] != "timestamp" {
            return None;
        }
        Some(timestamp_format(self.field, shape).unwrap_or("date-time"))
    }

    pub fn annotation(&self, v: &View<'_>, fw: &Framework) -> String {
        let route = self.binding != Binding::Payload;
        let mut ty = render_type(
            v,
            fw,
            target(self.field),
            route,
            self.timestamp(v),
            &mut Vec::new(),
        );
        if !self.required {
            ty.push_str(" | None");
        }
        ty
    }
}

// Keep framework aliases separate from user types named Decimal or datetime.
fn render_type<'a>(
    v: &'a View<'_>,
    fw: &Framework,
    id: &'a str,
    route: bool,
    format: Option<&str>,
    stack: &mut Vec<&'a str>,
) -> String {
    let shape = v.shape(id);
    match shape["type"].as_str() {
        Some("bigDecimal") => fw.local("Decimal"),
        Some("timestamp") if format == Some("epoch-seconds") => "float".into(),
        Some("timestamp") => fw.local("datetime"),
        Some("list" | "set" | "map") if !stack.contains(&id) => {
            stack.push(id);
            let map = shape["type"] == "map";
            let child = &shape[if map { "value" } else { "member" }];
            let inner = target(child);
            let format = if route {
                format
            } else {
                timestamp_format(child, v.shape(inner))
            };
            let mut ty = render_type(v, fw, inner, route, format, stack);
            stack.pop();
            if !route && !shape["traits"]["smithy.api#sparse"].is_null() {
                ty.push_str(" | None");
            }
            if map {
                format!("dict[str, {ty}]")
            } else {
                format!("list[{ty}]")
            }
        }
        _ if id == UNIT => "None".to_owned(),
        _ => v.strategy.render_type(v.model, id, false),
    }
}

#[derive(Default)]
pub(super) struct Types {
    pub imports: BTreeSet<Import>,
    pub datetime: bool,
    pub decimal: bool,
}

impl Types {
    pub fn add(&mut self, v: &View<'_>, member: &Member<'_>, flattened: bool) {
        let mut id = target(member.field);
        let mut seen = BTreeSet::new();
        while seen.insert(id) {
            let shape = v.shape(id);
            match shape["type"].as_str() {
                Some("map") => id = target(&shape["value"]),
                Some("list" | "set") => id = target(&shape["member"]),
                Some("structure" | "union" | "enum" | "intEnum") if id != UNIT => {
                    self.imports.insert(Import::new(v, id));
                    break;
                }
                Some("bigDecimal") => {
                    self.decimal |= flattened;
                    break;
                }
                Some("timestamp") => {
                    self.datetime |= member.timestamp(v) != Some("epoch-seconds");
                    break;
                }
                _ => break,
            }
        }
    }
}

fn needs_mask<'a>(v: &'a View<'_>, input: &'a str) -> bool {
    let mut visited = BTreeSet::new();
    let mut pending = vec![input];
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let shape = v.shape(id);
        for (_, field) in fields(shape) {
            if shape["type"] == "structure"
                && !field["traits"]["smithplates.codegen.http#explicitNull"].is_null()
            {
                return true;
            }
            pending.push(target(field));
        }
        for slot in ["member", "key", "value"] {
            if let Some(field) = shape.get(slot) {
                pending.push(target(field));
            }
        }
    }
    false
}

#[derive(Clone)]
pub(super) struct Operation<'a> {
    pub name: &'a str,
    pub method: String,
    pub tag: &'a str,
    pub traits: &'a Value,
    pub uri: &'a str,
    pub status: u64,
    pub ws: bool,
    pub auth: bool,
    pub input: &'a str,
    pub output: Option<&'a str>,
    pub members: Vec<Member<'a>>,
    pub body: Body,
    pub document_param: Option<String>,
    pub signature: Option<&'a str>,
    pub multipart: Option<(&'a str, &'a str)>,
    pub request: Option<Blob<'a>>,
    pub response: Option<Blob<'a>>,
    masked: OnceCell<bool>,
    pub success: Option<&'a str>,
    pub errors: Vec<&'a str>,
}

impl<'a> Operation<'a> {
    pub fn new(
        v: &View<'_>,
        shapes: &'a Value,
        id: &'a str,
        service_auth: bool,
    ) -> Result<Self, String> {
        let op = &shapes[id];
        let traits = &op["traits"];
        let service = &shapes[v.service];
        let auth = traits["smithy.api#auth"]
            .as_array()
            .or_else(|| service["traits"]["smithy.api#auth"].as_array())
            .map_or(service_auth, |schemes| {
                schemes.iter().any(|s| s != "smithy.api#noAuth")
            });
        let ws = !traits["smithplates.codegen.http#websocket"].is_null();
        let http = &traits["smithy.api#http"];
        let uri = http["uri"]
            .as_str()
            .ok_or_else(|| format!("{id}: missing @http URI"))?;
        let input = target(&op["input"]);
        let output = target(&op["output"]);
        let input_shape = &shapes[input];
        let output_shape = &shapes[output];
        let request = blob(shapes, input_shape);
        let response = blob(shapes, output_shape);
        let signature = payload(input_shape)
            .and_then(|m| m["traits"]["smithplates.codegen.http#signedBy"].as_str());
        let mut members = fields(input_shape)
            .filter(|_| input_shape["type"] == "structure")
            .map(|(k, f)| Member::new(v, k, f))
            .collect::<Result<Vec<_>, _>>()?;
        members.sort_by_key(|m| {
            (
                m.binding,
                if m.binding == Binding::Label {
                    uri.find(&format!("{{{}}}", m.key)).unwrap_or(usize::MAX)
                } else {
                    0
                },
            )
        });
        let body = if ws && members.is_empty() && input != UNIT {
            Body::Document
        } else if !members.iter().any(|m| m.binding == Binding::Payload) {
            Body::Empty
        } else if request.is_some() || members.iter().any(|m| m.binding != Binding::Payload) {
            Body::Members
        } else if members.len() == 1
            && !members[0].field["traits"]["smithy.api#nestedProperties"].is_null()
        {
            Body::Nested
        } else {
            Body::Document
        };
        let document_param = match body {
            Body::Nested => Some(members[0].param.clone()),
            Body::Document => Some(v.strategy.member(name(input))),
            _ => None,
        };
        let mut multipart = None;
        for m in &members {
            if let Some(filename) =
                m.field["traits"]["smithplates.codegen.http#multipartFile"].as_str()
            {
                if !request.is_some_and(|b| !b.streaming) {
                    return Err(format!(
                        "{id}: @multipartFile requires a non-streaming blob payload"
                    ));
                }
                if !members.iter().any(|f| {
                    f.key == filename
                        && f.required
                        && f.binding != Binding::Payload
                        && v.shape(target(f.field))["type"] == "string"
                }) {
                    return Err(format!(
                        "{id}: @multipartFile requires a required string route member '{filename}'"
                    ));
                }
                multipart = Some((m.wire, filename));
            }
        }
        let success = if output == UNIT {
            None
        } else if fields(output_shape).any(|(_, f)| !f["traits"]["smithy.api#httpHeader"].is_null())
        {
            Some(output)
        } else {
            Some(payload(output_shape).map_or(output, target))
        };
        let mut errors = Vec::new();
        for shape in [op, service] {
            for err in shape["errors"].as_array().into_iter().flatten().map(target) {
                if !errors.contains(&err) {
                    errors.push(err);
                }
            }
        }
        Ok(Self {
            name: name(id),
            method: v.strategy.function(name(id)),
            traits,
            uri,
            status: http["code"].as_u64().unwrap_or(200),
            tag: traits["smithy.api#tags"][0].as_str().unwrap_or("default"),
            ws,
            auth,
            input,
            output: (output != UNIT).then_some(output),
            members,
            body,
            document_param,
            signature,
            multipart,
            request,
            response,
            masked: OnceCell::new(),
            success,
            errors,
        })
    }

    // Only the response and REST client pages need to walk the input graph.
    pub fn masked(&self, v: &View<'_>) -> bool {
        *self.masked.get_or_init(|| {
            !self.ws
                && self.signature.is_none()
                && self.request.is_none()
                && self.body != Body::Empty
                && needs_mask(v, self.input)
        })
    }

    pub fn success_model(&self) -> Option<&'a str> {
        self.success.filter(|_| self.response.is_none())
    }

    pub fn response_models(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.success_model()
            .into_iter()
            .chain(self.errors.iter().copied())
    }

    pub fn extra_204(&self) -> bool {
        self.status != 204 && !self.traits["smithplates.codegen.http#emptySuccess"].is_null()
    }

    pub fn empty_response(&self) -> bool {
        self.success.is_none() || self.extra_204()
    }

    // Streaming successes are yielded directly by the transport context manager.
    pub fn parses_response(&self) -> bool {
        !self.download() || !self.errors.is_empty() || self.empty_response()
    }

    pub fn response_type(&self, types: impl Iterator<Item = String>) -> String {
        let mut names = Vec::new();
        for ty in types {
            if !names.contains(&ty) {
                names.push(ty);
            }
        }
        if self.empty_response() {
            names.push("None".into());
        }
        names.join(" | ")
    }

    pub fn bound(&self, binding: Binding) -> impl Iterator<Item = &Member<'a>> {
        self.members.iter().filter(move |m| m.binding == binding)
    }

    pub fn has(&self, binding: Binding) -> bool {
        self.bound(binding).next().is_some()
    }

    pub fn signed_json(&self) -> bool {
        self.signature.is_some() && self.request.is_none()
    }
    pub fn upload(&self) -> bool {
        self.request.is_some_and(|b| b.streaming)
    }
    pub fn download(&self) -> bool {
        self.response.is_some_and(|b| b.streaming)
    }
    pub fn member_json(&self) -> bool {
        self.body == Body::Members && self.request.is_none() && self.signature.is_none()
    }
}
