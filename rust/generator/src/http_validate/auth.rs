use super::{bindings::Request, has};
use serde_json::Value;
use std::collections::BTreeMap;

const BEARER: &str = "smithy.api#httpBearerAuth";
const API_KEY: &str = "smithy.api#httpApiKeyAuth";
const COOKIE: &str = "smithplates.codegen.http#httpCookieAuth";

fn definition(shapes: &Value, id: &str) -> bool {
    matches!(
        id,
        BEARER | API_KEY | COOKIE | "smithy.api#httpBasicAuth" | "smithy.api#httpDigestAuth"
    ) || has(&shapes[id], "smithy.api#authDefinition")
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Scheme<'a> {
    id: &'a str,
    header: bool,
    name: &'a str,
    prefix: Option<&'a str>,
}

impl<'a> Scheme<'a> {
    fn new(id: &'a str, config: &'a Value) -> Result<Self, String> {
        let name = config["name"].as_str().unwrap_or_default();
        let (header, name, prefix) = match id {
            BEARER => (true, "Authorization", Some("Bearer")),
            COOKIE => {
                if name.is_empty()
                    || !name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&c))
                {
                    return Err("@httpCookieAuth name must be a valid HTTP cookie name".into());
                }
                // A cookie consumes the whole Cookie header on the wire.
                (true, "Cookie", None)
            }
            API_KEY => {
                if name.is_empty() {
                    return Err("@httpApiKeyAuth name must not be empty".into());
                }
                match config["in"].as_str() {
                    Some("query") if config.get("scheme").is_some() => {
                        return Err(
                            "@httpApiKeyAuth scheme is only supported when in is 'header'".into(),
                        );
                    }
                    Some("header") => (true, name, config["scheme"].as_str()),
                    Some("query") => (false, name, None),
                    _ => {
                        return Err(
                            "@httpApiKeyAuth requires 'in' to be 'header' or 'query'".into()
                        );
                    }
                }
            }
            _ => return Err(format!("authentication scheme '{id}' is not supported")),
        };
        Ok(Self {
            id,
            header,
            name,
            prefix,
        })
    }
}

pub(super) struct Catalog<'a> {
    schemes: BTreeMap<&'a str, Scheme<'a>>,
    defaults: Vec<Scheme<'a>>,
}

#[derive(PartialEq, Eq)]
pub(super) struct Alternatives<'a> {
    active: Vec<Scheme<'a>>,
    optional: bool,
}

impl<'a> Catalog<'a> {
    pub(super) fn new(shapes: &'a Value, api: &'a Value) -> Result<Self, String> {
        let mut schemes = BTreeMap::new();
        for (id, config) in api["traits"].as_object().into_iter().flatten() {
            if definition(shapes, id) {
                schemes.insert(id.as_str(), Scheme::new(id, config)?);
            }
        }
        let mut catalog = Self {
            defaults: schemes.values().copied().collect(),
            schemes,
        };
        catalog.defaults = catalog.resolve(shapes, api)?;
        Ok(catalog)
    }

    fn resolve(&self, shapes: &Value, owner: &Value) -> Result<Vec<Scheme<'a>>, String> {
        let Some(auth) = owner["traits"].get("smithy.api#auth") else {
            return Ok(self.defaults.clone());
        };
        let mut result = Vec::new();
        for value in auth
            .as_array()
            .ok_or("@auth must be an array of scheme IDs")?
        {
            let id = value
                .as_str()
                .ok_or("@auth requires authentication scheme IDs")?;
            if !definition(shapes, id) {
                return Err(format!(
                    "@auth references '{id}', which is not a defined authentication scheme"
                ));
            }
            let scheme = self.schemes.get(id).ok_or_else(|| {
                format!("@auth references '{id}', but that scheme is not configured on the service")
            })?;
            if !result.contains(scheme) {
                result.push(*scheme);
            }
        }
        Ok(result)
    }

    pub(super) fn operation(&self, shapes: &Value, op: &Value) -> Result<Alternatives<'a>, String> {
        let active = self.resolve(shapes, op)?;
        let optional = !active.is_empty() && has(op, "smithy.api#optionalAuth");
        Ok(Alternatives { active, optional })
    }
}

impl Alternatives<'_> {
    pub(super) fn authenticated(&self) -> bool {
        !self.active.is_empty()
    }

    pub(super) fn bearer_only(&self) -> bool {
        self.active.iter().all(|s| s.id == BEARER)
    }

    pub(super) fn uses_header(&self, name: &str) -> bool {
        self.active
            .iter()
            .any(|s| s.header && s.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn check_bindings(&self, request: &Request<'_>) -> Result<(), String> {
        for (i, scheme) in self.active.iter().enumerate() {
            let name = scheme.name;
            let location = if scheme.header { "header" } else { "query" };
            for other in &self.active[..i] {
                let same_name = if scheme.header {
                    name.eq_ignore_ascii_case(other.name)
                } else {
                    name == other.name
                };
                let distinct = matches!((scheme.prefix, other.prefix), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b));
                if scheme.header == other.header && same_name && !distinct {
                    let key = if scheme.header {
                        name.to_ascii_lowercase()
                    } else {
                        name.into()
                    };
                    return Err(format!(
                        "authentication schemes collide on {location} '{key}'"
                    ));
                }
            }
            if scheme.header && request.uses_header(name) {
                return Err(format!(
                    "authentication conflicts with input member bound to header '{name}'"
                ));
            }
            if !scheme.header && request.uses_query(name) {
                return Err(format!(
                    "authentication conflicts with input member bound to query parameter '{name}'"
                ));
            }
        }
        if request.signed.is_some() || request.blob {
            for key in ["Content-Type", "Content-Length", "Transfer-Encoding"] {
                if request.uses_header(key) || self.uses_header(key) {
                    let reason = format!("cannot bind transport-controlled {key} header");
                    return Err(match request.signed {
                        Some(field) => {
                            format!("Invalid @signedBy on '{}${field}': {reason}", request.id)
                        }
                        None => reason,
                    });
                }
            }
        }
        Ok(())
    }
}
