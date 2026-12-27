use super::{UNIT, Value, View, WEBSOCKET, capitalize, endpoint, literal, members, name, target};
use std::collections::BTreeMap;

const PROBLEM: &str = "smithplates.codegen.http#httpProblem";

pub(super) struct Variant {
    pub ty: String,
    pub parser: Option<String>,
    pub status: u64,
    pub media_type: String,
    pub headers: String,
    pub static_headers: String,
}

crate::expose!(Variant {
    ty,
    status,
    media_type,
    headers,
    static_headers
});

fn pairs<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let entries = items
        .into_iter()
        .map(|(left, right)| format!("[{}, {}]", literal(left), literal(right)))
        .collect::<Vec<_>>();
    format!("[{}]", entries.join(", "))
}

fn static_headers(shape: &Value, wrapper: &Value) -> String {
    let mut headers = BTreeMap::new();
    if !shape["traits"][PROBLEM].is_null() || !wrapper["traits"][PROBLEM].is_null() {
        headers.insert("Content-Type", "application/problem+json");
    }
    let explicit = &shape["traits"]["smithplates.codegen.http#httpStaticHeader"];
    if let (Some(key), Some(value)) = (explicit["name"].as_str(), explicit["value"].as_str()) {
        headers.insert(key, value);
    }
    pairs(headers)
}

fn payload_type(v: &View<'_>, id: &str) -> Result<String, String> {
    let shape = v.shape(id);
    Ok(match shape["type"].as_str() {
        Some("list") => format!("List[{}]", payload_type(v, target(&shape["member"])?)?),
        Some("map") => format!(
            "Map[String, {}]",
            payload_type(v, target(&shape["value"])?)?
        ),
        Some("structure" | "union" | "enum" | "intEnum") | None => name(id).into(),
        Some(kind) => capitalize(kind),
    })
}

fn variant(
    v: &View<'_>,
    id: &str,
    status: u64,
    error: bool,
    websocket: bool,
) -> Result<Variant, String> {
    if id == UNIT {
        return Ok(Variant {
            ty: "__empty__".into(),
            parser: None,
            status,
            media_type: "null".into(),
            headers: "[]".into(),
            static_headers: "[]".into(),
        });
    }
    let shape = v.shape(id);
    if shape.is_null() {
        return Err(format!("Missing HTTP response shape {id}"));
    }
    let mut headers = Vec::new();
    let mut payloads = Vec::new();
    let mut count = 0;
    if !websocket {
        for (field, member) in members(shape) {
            count += 1;
            let traits = &member["traits"];
            if let Some(header) = traits["smithy.api#httpHeader"].as_str() {
                headers.push((field, if header.is_empty() { field } else { header }));
            } else if !traits["smithy.api#httpPayload"].is_null() {
                payloads.push(target(member)?);
            }
        }
    }
    let blob = payloads
        .first()
        .filter(|id| !error && v.shape(id)["type"] == "blob");
    let media_type = if !headers.is_empty() && headers.len() == count {
        "null".into()
    } else if let Some(blob) = blob {
        literal(
            v.shape(blob)["traits"]["smithy.api#mediaType"]
                .as_str()
                .unwrap_or("application/octet-stream"),
        )
    } else {
        literal("application/json")
    };
    // Only a sole explicit payload without headers replaces the success wrapper.
    let payload = match payloads.as_slice() {
        [only] if headers.is_empty() => Some(*only),
        _ => None,
    };
    let static_shape = payload
        .filter(|_| blob.is_none())
        .map(|id| v.shape(id))
        .unwrap_or(shape);
    let (model, ty) = match payload {
        Some(target) if !error => (target, payload_type(v, target)?),
        _ => (id, name(id).to_owned()),
    };
    Ok(Variant {
        ty,
        parser: blob.is_none().then(|| model.into()),
        status,
        media_type,
        headers: pairs(headers),
        static_headers: static_headers(static_shape, shape),
    })
}

fn error_status(shape: &Value, id: &str) -> Result<u64, String> {
    let traits = &shape["traits"];
    if traits["smithy.api#error"].is_null() {
        return Err(format!("{id} must declare @error"));
    }
    match (
        traits["smithy.api#httpError"].as_u64(),
        traits[PROBLEM]["code"].as_u64(),
    ) {
        (Some(a), Some(b)) if a != b => Err(format!(
            "{id}: @httpError and @httpProblem status codes disagree"
        )),
        (Some(code), _) | (_, Some(code)) => Ok(code),
        _ => Err(format!(
            "{id} must declare @httpError or @httpProblem(code: ...)"
        )),
    }
}

pub(super) fn variants(v: &View<'_>, operation: &str) -> Result<Vec<Variant>, String> {
    let op = v.shape(operation);
    let status = op["traits"]["smithy.api#http"]["code"]
        .as_u64()
        .unwrap_or(200);
    let websocket = !op["traits"][WEBSOCKET].is_null();
    let mut variants = vec![variant(
        v,
        endpoint(op, "output"),
        status,
        false,
        websocket,
    )?];
    let mut seen = std::collections::BTreeSet::new();
    for source in [op, v.shape(v.service)] {
        for error in source["errors"].as_array().into_iter().flatten() {
            let id = target(error)?;
            if seen.insert(id) {
                variants.push(variant(v, id, error_status(v.shape(id), id)?, true, false)?);
            }
        }
    }
    Ok(variants)
}
