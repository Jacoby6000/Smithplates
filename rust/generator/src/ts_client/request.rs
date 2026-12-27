use super::{Import, UNIT, Value, View, WEBSOCKET, endpoint, literal, members, name, target};

pub(super) struct Member {
    name: String,
    pub param: String,
    pub ty: String,
    pub required: bool,
    pub wire: String,
    pub list: bool,
    model: Option<String>,
    structured: bool,
}

crate::expose!(Member { param, ty, required, wire, list } computed { indent: Text });

fn model_id<'a>(v: &'a View<'_>, mut id: &'a str) -> Result<Option<&'a str>, String> {
    let mut visited = Vec::new();
    loop {
        if visited.contains(&id) {
            return Err(format!("Recursive collection in HTTP member: {id}"));
        }
        visited.push(id);
        let shape = v.shape(id);
        match shape["type"].as_str() {
            Some("map") => id = target(&shape["value"])?,
            Some("list" | "set") => id = target(&shape["member"])?,
            Some("structure" | "union" | "enum" | "intEnum") if id != UNIT => return Ok(Some(id)),
            _ => return Ok(None),
        }
    }
}

impl Member {
    pub fn indent(&self) -> &'static str {
        if self.required { "" } else { "  " }
    }

    fn new(v: &View<'_>, field: &str, member: &Value, wire: &str) -> Result<Self, String> {
        let id = target(member)?;
        let shape = v.shape(id);
        let model = model_id(v, id)?;
        let traits = &member["traits"];
        let ty = if id == UNIT {
            "null".into()
        } else if shape["type"] == "timestamp" && !traits["smithy.api#timestampFormat"].is_null() {
            if traits["smithy.api#timestampFormat"] == "epoch-seconds" {
                "number".into()
            } else {
                "string".into()
            }
        } else {
            v.strategy.render_type(v.model, id, false)
        };
        Ok(Self {
            name: field.into(),
            param: v.strategy.member(field),
            ty,
            required: !traits["smithy.api#required"].is_null(),
            wire: literal(if wire.is_empty() { field } else { wire }),
            list: shape["type"] == "list",
            model: model.map(str::to_owned),
            structured: model == Some(id),
        })
    }

    fn parameter(&self) -> String {
        let optional = if self.required { "" } else { " | null" };
        format!("{}: {}{optional}", self.param, self.ty)
    }

    fn data(&self) -> String {
        if self.structured {
            format!("dumpApiModel({})", self.param)
        } else {
            self.param.clone()
        }
    }
}

pub(super) struct Document {
    pub id: String,
    param: String,
    wrapper: String,
}

pub(super) struct Request {
    pub headers: Vec<Member>,
    pub labels: Vec<Member>,
    pub queries: Vec<Member>,
    pub body: Vec<Member>,
    pub document: Option<Document>,
    pub path: String,
    pub content_type: bool,
}

crate::expose!(Request { headers, queries, path, content_type } computed { params: TextList });

impl Request {
    pub fn new(v: &View<'_>, operation: &str) -> Result<Self, String> {
        let op = v.shape(operation);
        let uri = op["traits"]["smithy.api#http"]["uri"]
            .as_str()
            .ok_or_else(|| format!("{operation}: missing HTTP URI"))?;
        let websocket = !op["traits"][WEBSOCKET].is_null();
        let input = endpoint(op, "input");
        let shape = v.shape(input);
        let mut headers = Vec::new();
        let mut labels = Vec::new();
        let mut queries = Vec::new();
        let mut body = Vec::new();
        let mut content_type = false;
        let mut blob = false;
        let mut nested = None;
        if input != UNIT && shape["type"] == "structure" {
            for (field, member) in members(shape) {
                let traits = &member["traits"];
                if !traits["smithy.api#httpLabel"].is_null() {
                    labels.push(Member::new(v, field, member, field)?);
                } else if let Some(query) = traits["smithy.api#httpQuery"].as_str() {
                    queries.push(Member::new(v, field, member, query)?);
                } else if let Some(header) = traits["smithy.api#httpHeader"].as_str() {
                    content_type |= header.eq_ignore_ascii_case("content-type");
                    headers.push(Member::new(v, field, member, header)?);
                } else {
                    let id = target(member)?;
                    blob |= !traits["smithy.api#httpPayload"].is_null()
                        && v.shape(id)["type"] == "blob";
                    if !traits["smithy.api#nestedProperties"].is_null() {
                        nested = Some((field, id));
                    }
                    body.push(Member::new(v, field, member, field)?);
                }
            }
        } else if input != UNIT && !(websocket && shape["type"] == "union") {
            return Err(format!("{operation}: invalid HTTP input {input}"));
        }
        // Headers precede path labels (URI order), then queries and payload fields.
        labels.sort_by_key(|m| uri.find(&format!("{{{}}}", m.name)).unwrap_or(usize::MAX));
        let mut path = uri.to_owned();
        for label in &labels {
            let field = &label.name;
            let param = &label.param;
            path = path
                .replace(
                    &format!("{{{field}+}}"),
                    &format!("${{String({param}).split(\"/\").map(encodeRfc3986).join(\"/\")}}"),
                )
                .replace(
                    &format!("{{{field}}}"),
                    &format!("${{encodeRfc3986(String({param}))}}"),
                );
        }
        let has_route = !headers.is_empty() || !labels.is_empty() || !queries.is_empty();
        let document = if !has_route && !blob && (!body.is_empty() || (websocket && input != UNIT))
        {
            let (field, id) = nested
                .filter(|_| body.len() == 1)
                .unwrap_or((name(input), input));
            Some(Document {
                id: id.into(),
                param: v.strategy.member(field),
                wrapper: input.into(),
            })
        } else {
            None
        };
        Ok(Self {
            headers,
            labels,
            queries,
            body,
            document,
            path,
            content_type,
        })
    }

    pub fn imports(&self, v: &View<'_>) -> Vec<Import> {
        let mut imports = Vec::new();
        if let Some(doc) = &self.document {
            imports.push(Import::model(v, &doc.wrapper));
        }
        for member in self.route().chain(&self.body) {
            if let Some(id) = &member.model {
                imports.push(Import::model(v, id));
            }
        }
        imports
    }

    pub fn message_imports(&self, v: &View<'_>) -> impl Iterator<Item = Import> {
        self.body
            .iter()
            .filter_map(|m| m.model.as_deref())
            .map(|id| Import::model(v, id))
    }

    fn route(&self) -> impl Iterator<Item = &Member> {
        self.headers.iter().chain(&self.labels).chain(&self.queries)
    }

    pub fn params(&self) -> Vec<String> {
        let mut params: Vec<_> = self.route().map(Member::parameter).collect();
        if let Some(doc) = &self.document {
            params.push(format!("{}: {}", doc.param, name(&doc.id)));
        } else {
            params.extend(self.body.iter().map(Member::parameter));
        }
        params
    }

    pub fn body_expression(&self) -> Option<String> {
        if let Some(doc) = &self.document {
            return Some(format!("dumpApiModel({})", doc.param));
        }
        match self.body.as_slice() {
            [] => None,
            [member] => Some(member.data()),
            members => {
                let entries = members
                    .iter()
                    .map(|m| format!("{}: {}", literal(&m.name), m.data()))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!("{{ {entries} }}"))
            }
        }
    }
}
