use super::*;
use std::collections::BTreeMap;

pub(super) struct Resources<'a> {
    shapes: &'a Value,
    known: BTreeSet<&'a str>,
    operations: BTreeMap<&'a str, &'a str>,
}

impl<'a> Resources<'a> {
    pub(super) fn new(shapes: &'a Value, api: &'a Value) -> Self {
        let mut known = BTreeSet::new();
        let mut operations = BTreeMap::new();
        let mut pending: Vec<_> = refs(api, "resources").collect();
        pending.reverse();
        while let Some(id) = pending.pop() {
            if !known.insert(id) {
                continue;
            }
            let resource = &shapes[id];
            let lifecycle = ["create", "put", "read", "update", "delete", "list"]
                .into_iter()
                .filter_map(|key| resource.get(key).map(target));
            for op in lifecycle
                .chain(refs(resource, "operations"))
                .chain(refs(resource, "collectionOperations"))
            {
                operations.entry(op).or_insert(id);
            }
            pending.extend(
                resource["resources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .rev()
                    .map(target),
            );
        }
        Self {
            shapes,
            known,
            operations,
        }
    }

    pub(super) fn check(&self, operation: &str, input: &Value) -> Result<(), String> {
        let reference = &input["traits"]["smithy.api#references"][0];
        let resource = reference["resource"]
            .as_str()
            .or_else(|| self.operations.get(operation).copied());
        if let Some(id) = resource
            && !self.known.contains(id)
        {
            return Err(format!("input is bound to unknown resource '{id}'"));
        }
        for (key, member) in members(input) {
            let explicit = member["traits"]
                .get("smithy.api#resourceIdentifier")
                .map(|v| v.as_str().filter(|s| !s.is_empty()).unwrap_or(key));
            let mapped = reference["ids"]
                .as_object()
                .into_iter()
                .flatten()
                .find_map(|(k, v)| (v == key).then_some(k.as_str()));
            let Some(identifier) = explicit.or(mapped) else {
                continue;
            };
            let Some(resource) = resource else {
                return Err(format!(
                    "input member '{key}' is a resource identifier but input shape is not bound to a resource"
                ));
            };
            let ids = &self.shapes[resource]["identifiers"];
            if ids.get(identifier).is_none() {
                let declared = ids
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| k.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "input member '{key}' references resource identifier '{identifier}' but resource '{}' declares identifiers: {declared}",
                    name(resource)
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn body(member: &Value) -> bool {
    ![LABEL, QUERY, HEADER].iter().any(|key| has(member, key))
}

/// A signed structure may be reused across REST operations, but never as a
/// response, a WebSocket message, or a standalone nested model.
pub(super) fn signatures(
    model: &Value,
    service: &str,
    operations: &[String],
) -> Result<(), String> {
    let shapes = &model["shapes"];
    let mut signed = Vec::new();
    let wrong_position = "only supported on HTTP input payloads, not outputs or WebSockets";
    for (id, shape) in shapes.as_object().into_iter().flatten() {
        if has(shape, SIGNED) {
            return Err(format!("Invalid @signedBy on '{id}': {wrong_position}"));
        }
        for key in ["member", "key", "value"] {
            if has(&shape[key], SIGNED) {
                return Err(format!(
                    "Invalid @signedBy on '{id}${key}': {wrong_position}"
                ));
            }
        }
        for (key, field) in members(shape).filter(|(_, m)| has(m, SIGNED)) {
            signed.push((id.as_str(), key, field));
        }
    }
    if signed.is_empty() {
        return Ok(());
    }
    let mut inputs = BTreeSet::new();
    let mut excluded = BTreeSet::new();
    let mut include = |api: &str, ops: &[String]| {
        excluded.extend(refs(&shapes[api], "errors"));
        for id in ops {
            let op = &shapes[id];
            let input = target(&op["input"]);
            if has(op, SOCKET) {
                excluded.insert(input);
            } else {
                inputs.insert(input);
            }
            excluded.insert(target(&op["output"]));
            excluded.extend(refs(op, "errors"));
        }
    };
    include(service, operations);
    if shapes
        .as_object()
        .into_iter()
        .flatten()
        .any(|(id, s)| id != service && has(s, model::HTTP))
    {
        for other in model::services(model, model::HTTP)? {
            if other.id != service {
                include(&other.id, &other.operations);
            }
        }
    }
    signed.sort_by_key(|&(id, key, _)| (id, key));
    for (id, key, field) in signed {
        let shape = &shapes[id];
        let invalid = |reason: &str| format!("Invalid @signedBy on '{id}${key}': {reason}");
        if !inputs.contains(id) || excluded.contains(id) || shape["type"] != "structure" {
            return Err(invalid(wrong_position));
        }
        if !has(field, PAYLOAD) || !has(field, REQUIRED) || !body(field) {
            return Err(invalid("requires a required @httpPayload member"));
        }
        if has(&shapes[target(field)], "smithy.api#streaming") {
            return Err(invalid("streaming payloads cannot be signed"));
        }
        let signature = field["traits"][SIGNED].as_str().unwrap_or_default();
        let Some(sibling) = shape["members"].get(signature) else {
            return Err(invalid(&format!("unknown signature member '{signature}'")));
        };
        if signature == key {
            return Err(invalid("a payload cannot sign itself"));
        }
        if !has(sibling, REQUIRED) {
            return Err(invalid(&format!(
                "signature member '{signature}' must be required"
            )));
        }
        if body(sibling) {
            return Err(invalid(&format!(
                "signature member '{signature}' must use @httpHeader, @httpQuery, or @httpLabel"
            )));
        }
        if members(shape).filter(|(_, m)| body(m)).count() != 1 {
            return Err(invalid("the signed payload must be the only body member"));
        }
        if shapes[target(sibling)]["type"] != "string" {
            return Err(invalid(&format!(
                "signature member '{signature}' must target a string"
            )));
        }
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
enum Route<'a> {
    Header(&'a str),
    Label(usize),
    Query(&'a str),
}

pub(super) struct Request<'a> {
    pub(super) id: &'a str,
    pub(super) blob: bool,
    pub(super) signed: Option<&'a str>,
    routes: Vec<(&'a str, Route<'a>)>,
}

impl<'a> Request<'a> {
    pub(super) fn new(shapes: &'a Value, id: &'a str, uri: &str) -> Result<Self, String> {
        let input = &shapes[id];
        let mut request = Self {
            id,
            blob: false,
            signed: None,
            routes: Vec::new(),
        };
        let path = uri.split('?').next().unwrap_or_default();
        let mut labels = Vec::new();
        let mut greedy = None;
        for part in path.split('/').filter(|s| s.contains(['{', '}'])) {
            let label = part
                .strip_prefix('{')
                .and_then(|v| v.strip_suffix('}'))
                .ok_or_else(|| format!("invalid URI label '{part}'"))?;
            let key = label.strip_suffix('+').unwrap_or(label);
            if key.is_empty() || labels.contains(&key) {
                return Err(format!("empty or duplicate URI label '{part}'"));
            }
            if label != key && greedy.replace(key).is_some() {
                return Err("an @http URI may contain only one greedy label".into());
            }
            labels.push(key);
        }
        let mut payload = None;
        for (key, member) in members(input).filter(|_| input["type"] == "structure") {
            let wire = |binding: &str| {
                member["traits"][binding]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(key)
            };
            if [LABEL, QUERY, HEADER, PAYLOAD]
                .into_iter()
                .filter(|t| has(member, t))
                .count()
                > 1
            {
                return Err(format!(
                    "input member '{key}' has conflicting HTTP bindings"
                ));
            }
            let route = if has(member, LABEL) {
                if !has(member, REQUIRED) {
                    return Err(format!("@httpLabel member '{key}' must be required"));
                }
                let index = labels
                    .iter()
                    .position(|&label| label == key)
                    .ok_or_else(|| {
                        format!("@httpLabel member '{key}' does not match a URI label in '{uri}'")
                    })?;
                if greedy == Some(key)
                    && !matches!(
                        shapes[target(member)]["type"].as_str(),
                        Some("string" | "enum")
                    )
                {
                    return Err(format!(
                        "greedy @httpLabel member '{key}' must target a string"
                    ));
                }
                match shapes[target(member)]["type"].as_str() {
                    Some(
                        "string" | "enum" | "intEnum" | "timestamp" | "boolean" | "byte" | "short"
                        | "integer" | "long" | "bigInteger" | "float" | "double" | "bigDecimal",
                    ) => (),
                    _ => {
                        return Err(format!(
                            "@httpLabel member '{key}' must target a scalar shape"
                        ));
                    }
                }
                Route::Label(index)
            } else if has(member, QUERY) {
                let name = wire(QUERY);
                if request.uses_query(name) {
                    return Err(format!(
                        "multiple input members bound to query parameter '{name}'"
                    ));
                }
                Route::Query(name)
            } else if has(member, HEADER) {
                let name = wire(HEADER);
                if request.uses_header(name) {
                    return Err(format!("multiple input members bound to header '{name}'"));
                }
                Route::Header(name)
            } else {
                if has(member, PAYLOAD) {
                    if payload.replace(key).is_some() {
                        return Err(format!("{id}: multiple @httpPayload members"));
                    }
                    request.blob = shapes[target(member)]["type"] == "blob";
                    request.signed = has(member, SIGNED).then_some(key);
                }
                if has(member, "smithy.api#nestedProperties")
                    && shapes[target(member)]["type"] != "structure"
                {
                    return Err(format!(
                        "{id}${key}: @nestedProperties must target a structure"
                    ));
                }
                continue;
            };
            request.routes.push((key, route));
        }
        for (index, key) in labels.iter().enumerate() {
            if !request
                .routes
                .iter()
                .any(|(_, r)| *r == Route::Label(index))
            {
                return Err(format!(
                    "URI label '{{{key}}}' has no matching @httpLabel input member"
                ));
            }
        }
        if let Some(key) = payload
            && members(input).count() != request.routes.len() + 1
        {
            return Err(format!(
                "{id}${key}: @httpPayload must be the only body member"
            ));
        }
        Ok(request)
    }

    pub(super) fn uses_header(&self, name: &str) -> bool {
        self.routes
            .iter()
            .any(|(_, r)| matches!(r, Route::Header(key) if key.eq_ignore_ascii_case(name)))
    }

    pub(super) fn uses_query(&self, name: &str) -> bool {
        self.routes.iter().any(|(_, r)| *r == Route::Query(name))
    }

    pub(super) fn flattened(&self) -> bool {
        self.blob || !self.routes.is_empty()
    }

    pub(super) fn order_warning(&self, service: &str, op: &str) -> Option<String> {
        let declared: Vec<_> = self.routes.iter().map(|(key, _)| *key).collect();
        let mut sorted: Vec<_> = self.routes.iter().collect();
        sorted.sort_by_key(|(_, route)| match route {
            Route::Header(_) => 0,
            Route::Label(index) => index + 1,
            Route::Query(_) => usize::MAX,
        });
        let expected: Vec<_> = sorted.iter().map(|(key, _)| *key).collect();
        (declared != expected).then(|| format!(
            "HTTP operation '{op}' on service '{service}' (input {}) declares route input members out of order: [{}]; expected headers, then URI path labels in URI order, then queries: [{}]",
            self.id, declared.join(", "), expected.join(", ")
        ))
    }
}

pub(super) fn response(id: &str, shape: &Value) -> Result<(), String> {
    let mut payload = None;
    let mut body = 0;
    for (key, member) in members(shape) {
        if has(member, HEADER) {
            if has(member, PAYLOAD) {
                return Err(format!(
                    "{id}${key}: conflicting @httpHeader and @httpPayload bindings"
                ));
            }
            continue;
        }
        body += 1;
        if has(member, PAYLOAD) && payload.replace(key).is_some() {
            return Err(format!("{id}: multiple @httpPayload members"));
        }
    }
    if let Some(key) = payload
        && body != 1
    {
        return Err(format!(
            "{id}${key}: @httpPayload must be the only response body member"
        ));
    }
    Ok(())
}
