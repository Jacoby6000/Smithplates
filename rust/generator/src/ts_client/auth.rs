use super::{View, literal, push_unique};
use serde_json::Value;

const COOKIE: &str = "smithplates.codegen.http#httpCookieAuth";
const API_KEY: &str = "smithy.api#httpApiKeyAuth";
const BEARER: &str = "smithy.api#httpBearerAuth";
const ANONYMOUS: &str = "smithy.api#noAuth";

pub(super) struct Scheme {
    pub id: String,
    pub location: String,
    pub name: String,
    pub prefix: String,
}

crate::expose!(Scheme {
    id,
    location,
    name,
    prefix
});

fn selection(traits: &Value) -> Result<Option<Vec<&str>>, String> {
    let Some(auth) = traits.get("smithy.api#auth") else {
        return Ok(None);
    };
    let mut ordered = Vec::new();
    for id in auth.as_array().ok_or("@auth must be an array")? {
        push_unique(
            &mut ordered,
            id.as_str().ok_or("@auth must contain scheme IDs")?,
        );
    }
    Ok(Some(ordered))
}

pub(super) fn schemes(v: &View<'_>) -> Result<Vec<Scheme>, String> {
    let traits = &v.shape(v.service)["traits"];
    let mut ids = selection(traits)?.unwrap_or_default();
    let mut configured = traits
        .as_object()
        .into_iter()
        .flat_map(|obj| obj.keys())
        .map(String::as_str)
        .filter(|id| {
            matches!(
                *id,
                COOKIE
                    | API_KEY
                    | BEARER
                    | "smithy.api#httpBasicAuth"
                    | "smithy.api#httpDigestAuth"
            ) || !v.shape(id)["traits"]["smithy.api#authDefinition"].is_null()
        })
        .collect::<Vec<_>>();
    configured.sort_unstable();
    for id in configured {
        push_unique(&mut ids, id);
    }
    ids.into_iter()
        .map(|id| {
            let config = &traits[id];
            if config.is_null() {
                return Err(format!(
                    "{}: authentication scheme {id} is not configured",
                    v.service
                ));
            }
            let name = config["name"].as_str().unwrap_or_default();
            let (location, name, prefix) = match id {
                BEARER => ("header", "Authorization", Some("Bearer")),
                COOKIE
                    if !name.is_empty()
                        && name.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b)
                        }) =>
                {
                    ("cookie", name, None)
                }
                COOKIE => return Err("Invalid @httpCookieAuth name".into()),
                API_KEY => {
                    let location = config["in"].as_str().unwrap_or_default();
                    let prefix = config["scheme"].as_str();
                    if name.is_empty()
                        || !matches!(location, "header" | "query")
                        || (location == "query" && prefix.is_some())
                    {
                        return Err(format!(
                            "{}: invalid @httpApiKeyAuth configuration",
                            v.service
                        ));
                    }
                    (location, name, prefix)
                }
                _ => return Err(format!("Unsupported authentication scheme: {id}")),
            };
            Ok(Scheme {
                id: id.into(),
                location: location.into(),
                name: literal(name),
                prefix: prefix.map(literal).unwrap_or_else(|| "null".into()),
            })
        })
        .collect()
}

pub(super) struct Auth {
    pub alternatives: Vec<String>,
    pub anonymous: bool,
    pub uses_auth: bool,
    pub cookie: bool,
}

crate::expose!(Auth {
    alternatives,
    anonymous
});

impl Auth {
    pub fn new(v: &View<'_>, operation: &str, schemes: &[Scheme]) -> Result<Self, String> {
        let traits = &v.shape(operation)["traits"];
        let mut ids = selection(traits)?
            .or(selection(&v.shape(v.service)["traits"])?)
            .unwrap_or_else(|| schemes.iter().map(|s| s.id.as_str()).collect());
        for id in &ids {
            if !schemes.iter().any(|s| s.id == *id) {
                return Err(format!(
                    "{operation}: authentication scheme {id} is not configured"
                ));
            }
        }
        let uses_auth = !ids.is_empty();
        let anonymous = !uses_auth || !traits["smithy.api#optionalAuth"].is_null();
        if anonymous {
            ids.push(ANONYMOUS);
        }
        Ok(Self {
            uses_auth,
            anonymous,
            cookie: ids.contains(&COOKIE),
            alternatives: ids.into_iter().map(literal).collect(),
        })
    }
}
