use super::{has, members};
use crate::View;
use serde_json::Value;
use std::collections::BTreeMap;

const BEARER: &str = "smithy.api#httpBearerAuth";
const API_KEY: &str = "smithy.api#httpApiKeyAuth";
const COOKIE: &str = "smithplates.codegen.http#httpCookieAuth";

#[derive(Clone, Copy)]
pub(super) struct Scheme<'a> {
    pub id: &'a str,
    pub location: &'a str,
    pub name: &'a str,
    pub prefix: Option<&'a str>,
}

crate::expose!(Scheme<'_> { id, location, name, prefix });

pub(super) struct Auth<'a> {
    configured: BTreeMap<&'a str, Scheme<'a>>,
    defaults: Vec<Scheme<'a>>,
}

impl<'a> Auth<'a> {
    pub fn service(v: &'a View<'_>) -> Result<Self, String> {
        let service = v.shape(v.service);
        let mut configured = BTreeMap::new();
        for (id, value) in service["traits"].as_object().into_iter().flatten() {
            let id = id.as_str();
            let name = value["name"].as_str().unwrap_or_default();
            let (location, name, prefix) = match id {
                BEARER => ("header", "Authorization", Some("Bearer")),
                API_KEY => {
                    let location = value["in"].as_str().unwrap_or_default();
                    let prefix = value["scheme"].as_str();
                    if name.is_empty() || !matches!(location, "header" | "query") {
                        return Err(
                            "expected @httpApiKeyAuth name and header or query location".into()
                        );
                    }
                    if location == "query" && prefix.is_some() {
                        return Err(
                            "@httpApiKeyAuth scheme is only supported when in is 'header'".into(),
                        );
                    }
                    (location, name, prefix)
                }
                COOKIE => {
                    if name.is_empty()
                        || !name
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&c))
                    {
                        return Err("@httpCookieAuth name must be a valid HTTP cookie name".into());
                    }
                    ("cookie", name, None)
                }
                "smithy.api#httpBasicAuth" | "smithy.api#httpDigestAuth" => {
                    return Err(format!("unsupported authentication scheme '{id}'"));
                }
                _ if has(v.shape(id), "smithy.api#authDefinition") => {
                    return Err(format!("unsupported authentication scheme '{id}'"));
                }
                _ => continue,
            };
            configured.insert(
                id,
                Scheme {
                    id,
                    location,
                    name,
                    prefix,
                },
            );
        }
        let mut auth = Self {
            defaults: configured.values().copied().collect(),
            configured,
        };
        auth.defaults = auth.alternatives(service)?;
        Ok(auth)
    }

    fn alternatives(&self, shape: &Value) -> Result<Vec<Scheme<'a>>, String> {
        let Some(auth) = shape["traits"].get("smithy.api#auth") else {
            return Ok(self.defaults.clone());
        };
        let mut alternatives = Vec::new();
        for id in auth.as_array().ok_or("expected an @auth list")? {
            let id = id.as_str().ok_or("expected an @auth scheme ID")?;
            let scheme = self.configured.get(id).ok_or_else(|| {
                format!("@auth references unsupported or unconfigured authentication scheme '{id}'")
            })?;
            if !alternatives.iter().any(|s: &Scheme<'_>| s.id == id) {
                alternatives.push(*scheme);
            }
        }
        Ok(alternatives)
    }

    pub fn operation(&self, operation: &Value, input: &Value) -> Result<Vec<Scheme<'a>>, String> {
        let schemes = self.alternatives(operation)?;
        for (i, scheme) in schemes.iter().enumerate() {
            let (header, name) = scheme.binding();
            let matches = |value: &str| {
                if header {
                    name.eq_ignore_ascii_case(value)
                } else {
                    name == value
                }
            };
            for other in &schemes[..i] {
                let (other_header, other_name) = other.binding();
                if header == other_header
                    && matches(other_name)
                    && !matches!((scheme.prefix, other.prefix), (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b))
                {
                    return Err(format!("authentication schemes collide on '{name}'"));
                }
            }
            let binding = if header {
                "smithy.api#httpHeader"
            } else {
                "smithy.api#httpQuery"
            };
            if members(input)
                .any(|(_, member)| member["traits"][binding].as_str().is_some_and(matches))
            {
                return Err(format!(
                    "authentication conflicts with input member bound to '{name}'"
                ));
            }
        }
        Ok(schemes)
    }
}

impl Scheme<'_> {
    fn binding(&self) -> (bool, &str) {
        match self.location {
            "cookie" => (true, "Cookie"),
            "query" => (false, self.name),
            _ => (true, self.name),
        }
    }
}
