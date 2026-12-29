use super::{literal, response_key};
use crate::{View, name};
use serde_json::Value;
use std::collections::BTreeSet;

const UNIT: &str = "smithy.api#Unit";
const PROBLEM: &str = "smithplates.codegen.http#httpProblem";
const STATIC_HEADER: &str = "smithplates.codegen.http#httpStaticHeader";
type Headers = Vec<(String, String)>;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Variant {
    // Equal wire type names can refer to different shapes (e.g. blob aliases).
    model: Option<String>,
    type_name: String,
    pub status: u64,
    media_type: Option<String>,
    headers: Headers,
    static_headers: Headers,
}

crate::expose!(Variant { status } computed {
    type_literal: Text,
    media_type_literal: Text,
    has_headers: Bool,
    has_static_headers: Bool,
    header_pairs: Text,
    static_header_pairs: Text
});

impl Variant {
    pub fn type_literal(&self) -> String {
        literal(&self.type_name)
    }

    pub fn media_type_literal(&self) -> String {
        super::optional_literal(&self.media_type)
    }

    pub fn has_headers(&self) -> bool {
        !self.headers.is_empty()
    }

    pub fn has_static_headers(&self) -> bool {
        !self.static_headers.is_empty()
    }

    pub fn header_pairs(&self) -> String {
        pairs(&self.headers)
    }

    pub fn static_header_pairs(&self) -> String {
        pairs(&self.static_headers)
    }

    fn empty(status: u64) -> Self {
        Self {
            model: None,
            type_name: "__empty__".into(),
            status,
            media_type: None,
            headers: Vec::new(),
            static_headers: Vec::new(),
        }
    }
}

fn pairs(headers: &Headers) -> String {
    let items = headers
        .iter()
        .map(|(k, v)| format!("({}, {})", Value::String(k.clone()), literal(v)))
        .collect::<Vec<_>>();
    let suffix = if items.len() == 1 { "," } else { "" };
    format!("({}{suffix})", items.join(", "))
}

fn attribute(v: &View<'_>, shape: &Value, field: &str, member: &Value) -> String {
    if v.role == "client" {
        return member["traits"]["smithy.api#jsonName"]
            .as_str()
            .unwrap_or(field)
            .into();
    }
    let keyword = matches!(field, "True" | "False" | "None")
        || (field != "id" && v.strategy.member(field) == format!("{field}_"));
    let mut attr = field.to_owned();
    if keyword || field.starts_with('_') {
        while shape["members"].get(&attr).is_some() {
            attr.insert_str(0, "field_");
        }
    }
    attr
}

fn static_headers(container: &Value, source: &Value) -> Result<Headers, String> {
    let mut headers = Vec::new();
    if let Some(header) = source["traits"].get(STATIC_HEADER) {
        let field = |key: &str| {
            header[key]
                .as_str()
                .ok_or_else(|| format!("@httpStaticHeader requires '{key}'"))
        };
        headers.push((field("name")?.into(), field("value")?.into()));
    }
    if [container, source]
        .iter()
        .any(|s| s["traits"].get(PROBLEM).is_some())
        && !headers.iter().any(|(k, _)| k == "Content-Type")
    {
        headers.push(("Content-Type".into(), "application/problem+json".into()));
        headers.sort();
    }
    Ok(headers)
}

fn payload_type(v: &View<'_>, id: &str) -> Result<String, String> {
    let mut target = id;
    let mut seen = BTreeSet::new();
    let mut result = String::new();
    loop {
        if !seen.insert(target) {
            return Err(format!("{id}: recursive payload collection"));
        }
        let shape = v.shape(target);
        match shape["type"].as_str() {
            Some(kind @ ("list" | "map")) => {
                let (prefix, child) = if kind == "list" {
                    ("List[", "member")
                } else {
                    ("Map[String, ", "value")
                };
                result.push_str(prefix);
                target = shape[child]["target"]
                    .as_str()
                    .ok_or_else(|| format!("{target}: missing {child} target"))?;
            }
            Some(
                kind @ ("string" | "integer" | "long" | "float" | "double" | "bigDecimal"
                | "bigInteger" | "boolean" | "blob" | "document" | "timestamp"),
            ) if !target.starts_with("smithy.api#") => {
                result.push_str(&kind[..1].to_ascii_uppercase());
                result.push_str(&kind[1..]);
                break;
            }
            None if !target.starts_with("smithy.api#") => {
                return Err(format!("undefined payload shape '{target}'"));
            }
            _ if result.is_empty() => return Ok(response_key(v, target).to_owned()),
            _ => {
                result.push_str(name(target));
                break;
            }
        }
    }
    result.push_str(&"]".repeat(seen.len() - 1));
    Ok(result)
}

fn resolve(
    v: &View<'_>,
    id: &str,
    status: u64,
    error: bool,
    websocket: bool,
) -> Result<Variant, String> {
    if !(100..=599).contains(&status) {
        return Err(format!("{id}: invalid HTTP status {status}"));
    }
    if id == UNIT {
        return Ok(Variant::empty(status));
    }
    let shape = v.shape(id);
    if shape["type"] != "structure" && !(websocket && shape["type"] == "union") {
        return Err(format!("invalid HTTP response shape '{id}'"));
    }
    let members = shape["members"].as_object();
    let mut headers = Vec::new();
    let mut payload = None;
    for (field, member) in members.into_iter().flatten() {
        let traits = &member["traits"];
        if let Some(header) = traits["smithy.api#httpHeader"].as_str() {
            if !websocket {
                let wire = if header.is_empty() { field } else { header };
                headers.push((attribute(v, shape, field, member), wire.to_owned()));
            }
        } else if traits.get("smithy.api#httpPayload").is_some() {
            let target = member["target"]
                .as_str()
                .ok_or_else(|| format!("{id}${field}: missing payload target"))?;
            if payload.replace(target).is_some() {
                return Err(format!("{id}: multiple @httpPayload members"));
            }
        }
    }
    let blob = payload.filter(|target| {
        !error && (*target == "smithy.api#Blob" || v.shape(target)["type"] == "blob")
    });
    let media_type = if !headers.is_empty() && headers.len() == members.map_or(0, |m| m.len()) {
        None
    } else if let Some(blob) = blob {
        Some(
            v.shape(blob)["traits"]["smithy.api#mediaType"]
                .as_str()
                .unwrap_or("application/octet-stream")
                .into(),
        )
    } else {
        Some("application/json".into())
    };
    let flattened = payload.filter(|_| headers.is_empty() && !websocket);
    // Binary payloads keep the wrapper's static headers. Modeled errors keep its identity.
    let source = flattened
        .filter(|_| blob.is_none())
        .map_or(shape, |id| v.shape(id));
    let (model, type_name) = match flattened {
        Some(target) if !error => (target, payload_type(v, target)?),
        _ => (id, response_key(v, id).to_owned()),
    };
    Ok(Variant {
        model: (model != UNIT).then(|| model.to_owned()),
        type_name,
        status,
        media_type,
        headers,
        static_headers: static_headers(shape, source)?,
    })
}

pub(super) fn errors(v: &View<'_>, owner: &Value) -> Result<Vec<Variant>, String> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for error in owner["errors"].as_array().into_iter().flatten() {
        let id = error["target"]
            .as_str()
            .ok_or("missing HTTP error target")?;
        if !seen.insert(id) {
            continue;
        }
        let traits = &v.shape(id)["traits"];
        if traits.get("smithy.api#error").is_none() {
            return Err(format!("{id}: HTTP error shape must declare @error"));
        }
        let http = traits["smithy.api#httpError"].as_u64();
        let problem = traits[PROBLEM]["code"].as_u64();
        if http.is_some() && problem.is_some() && http != problem {
            return Err(format!(
                "{id}: conflicting @httpError and @httpProblem status codes"
            ));
        }
        let status = http
            .or(problem)
            .ok_or_else(|| format!("{id}: missing @httpError or @httpProblem code"))?;
        result.push(resolve(v, id, status, true, false)?);
    }
    Ok(result)
}

pub(crate) fn success(
    v: &View<'_>,
    output: Option<&str>,
    status: u64,
    websocket: bool,
) -> Result<Variant, String> {
    resolve(v, output.unwrap_or(UNIT), status, false, websocket)
}

pub(super) fn variants(
    v: &View<'_>,
    id: &str,
    op: &Value,
    websocket: bool,
    service_errors: &[Variant],
) -> Result<Vec<Variant>, String> {
    let http = op["traits"]
        .get("smithy.api#http")
        .ok_or_else(|| format!("{id}: missing @http"))?;
    let status = match http.get("code") {
        Some(code) => code
            .as_u64()
            .ok_or_else(|| format!("{id}: invalid HTTP status {code}"))?,
        None => 200,
    };
    let output = op["output"]["target"].as_str();
    let mut variants = vec![success(v, output, status, websocket)?];
    variants.extend(errors(v, op)?);
    if v.role == "client" {
        variants.extend_from_slice(service_errors);
        let mut seen = BTreeSet::new();
        variants.retain(|variant| {
            seen.insert((
                variant
                    .model
                    .clone()
                    .unwrap_or_else(|| variant.type_name.clone()),
                variant.status,
            ))
        });
        if op["traits"]
            .get("smithplates.codegen.http#emptySuccess")
            .is_some()
            && !variants.iter().any(|v| v.status == 204)
        {
            variants.push(Variant::empty(204));
        }
    }
    Ok(variants)
}
