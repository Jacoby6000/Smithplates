use crate::View;
use serde_json::Value;

const BEARER: &str = "smithy.api#httpBearerAuth";
const API_KEY: &str = "smithy.api#httpApiKeyAuth";
const COOKIE: &str = "smithplates.codegen.http#httpCookieAuth";
const ANONYMOUS: &str = "smithy.api#noAuth";

pub(super) struct SchemeLiterals {
    pub id: String,
    pub location: String,
    pub name: String,
    pub prefix: String,
}

crate::expose!(SchemeLiterals {
    id,
    location,
    name,
    prefix
});

pub(super) struct Scheme {
    id: String,
    location: String,
    name: String,
    prefix: Option<String>,
}

impl Scheme {
    fn wire_binding(&self) -> (&str, &str) {
        if self.location == "cookie" {
            ("header", "Cookie")
        } else {
            (&self.location, &self.name)
        }
    }

    pub fn literals(&self, client: bool) -> SchemeLiterals {
        let prefix = match &self.prefix {
            Some(text)
                if !client
                    && !text.contains(['"', '\\'])
                    && (text.contains('\n') || text.encode_utf16().count() > 100) =>
            {
                format!("\"\"\"{text}\"\"\"")
            }
            prefix => super::optional_literal(prefix),
        };
        SchemeLiterals {
            id: super::literal(&self.id),
            location: super::literal(&self.location),
            name: super::literal(&self.name),
            prefix,
        }
    }
}

pub(super) struct ServiceAuth {
    pub schemes: Vec<Scheme>,
    defaults: Vec<String>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Auth {
    ids: Vec<String>,
    pub anonymous: bool,
}

crate::expose!(Auth { anonymous } computed { formatted_ids: Text });

impl Auth {
    pub fn formatted_ids(&self) -> String {
        super::string_tuple(&self.ids, 12)
    }

    pub fn authenticated(&self) -> bool {
        self.ids.iter().any(|id| id != ANONYMOUS)
    }
}

fn scheme(id: &str, config: &Value) -> Result<Scheme, String> {
    let name = config["name"].as_str().unwrap_or_default();
    let (location, name, prefix) = match id {
        BEARER => ("header", "Authorization", Some("Bearer")),
        API_KEY => {
            if name.is_empty() {
                return Err("@httpApiKeyAuth name must not be empty".into());
            }
            let prefix = config["scheme"].as_str();
            match config["in"].as_str() {
                Some("header") => ("header", name, prefix),
                Some("query") if prefix.is_none() => ("query", name, None),
                Some("query") => return Err("@httpApiKeyAuth scheme requires 'header'".into()),
                _ => return Err("@httpApiKeyAuth requires 'header' or 'query'".into()),
            }
        }
        COOKIE => {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b))
            {
                return Err("@httpCookieAuth name must be a valid HTTP cookie name".into());
            }
            ("cookie", name, None)
        }
        _ => return Err(format!("unsupported authentication scheme '{id}'")),
    };
    Ok(Scheme {
        id: id.into(),
        location: location.into(),
        name: name.into(),
        prefix: prefix.map(str::to_owned),
    })
}

fn alternatives(
    id: &str,
    traits: &Value,
    schemes: &[Scheme],
    defaults: &[String],
) -> Result<Vec<String>, String> {
    let Some(auth) = traits.get("smithy.api#auth") else {
        return Ok(defaults.to_vec());
    };
    let mut ids = Vec::new();
    for value in auth
        .as_array()
        .ok_or_else(|| format!("{id}: invalid @auth list"))?
    {
        let scheme = value
            .as_str()
            .ok_or_else(|| format!("{id}: invalid @auth scheme"))?;
        if !schemes.iter().any(|s| s.id == scheme) {
            return Err(format!(
                "{id}: @auth references unconfigured scheme '{scheme}'"
            ));
        }
        if !ids.iter().any(|s| s == scheme) {
            ids.push(scheme.to_owned());
        }
    }
    Ok(ids)
}

impl ServiceAuth {
    pub fn extract(v: &View<'_>) -> Result<Self, String> {
        let traits = &v.shape(v.service)["traits"];
        let mut schemes = Vec::new();
        for (id, config) in traits.as_object().into_iter().flatten() {
            if matches!(
                id.as_str(),
                BEARER
                    | API_KEY
                    | COOKIE
                    | "smithy.api#httpBasicAuth"
                    | "smithy.api#httpDigestAuth"
            ) || v.shape(id)["traits"]
                .get("smithy.api#authDefinition")
                .is_some()
            {
                schemes.push(scheme(id, config).map_err(|e| format!("{}: {e}", v.service))?);
            }
        }
        schemes.sort_by(|a, b| a.id.cmp(&b.id));
        let configured = schemes.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        let defaults = alternatives(v.service, traits, &schemes, &configured)?;
        // Explicit defaults come first; operation-only schemes retain sorted order.
        schemes.sort_by_key(|s| {
            defaults
                .iter()
                .position(|id| id == &s.id)
                .unwrap_or(defaults.len())
        });
        Ok(Self { schemes, defaults })
    }

    pub fn operation(&self, v: &View<'_>, id: &str, operation: &Value) -> Result<Auth, String> {
        let traits = &operation["traits"];
        let mut ids = alternatives(id, traits, &self.schemes, &self.defaults)?;
        if !ids.is_empty() {
            let input = operation["input"]["target"]
                .as_str()
                .unwrap_or("smithy.api#Unit");
            self.validate_bindings(id, v.shape(input), &ids)?;
        }
        let anonymous = ids.is_empty() || traits.get("smithy.api#optionalAuth").is_some();
        if v.role == "client" && anonymous {
            ids.push(ANONYMOUS.into());
        }
        Ok(Auth { ids, anonymous })
    }

    fn validate_bindings(&self, id: &str, input: &Value, ids: &[String]) -> Result<(), String> {
        let active = self
            .schemes
            .iter()
            .filter(|s| ids.contains(&s.id))
            .collect::<Vec<_>>();
        for (index, scheme) in active.iter().enumerate() {
            let (location, name) = scheme.wire_binding();
            let matches = |other: &str| {
                if location == "header" {
                    name.eq_ignore_ascii_case(other)
                } else {
                    name == other
                }
            };
            for other in &active[..index] {
                let (other_location, other_name) = other.wire_binding();
                let distinct = matches!((&scheme.prefix, &other.prefix),
                    (Some(a), Some(b)) if !a.eq_ignore_ascii_case(b));
                if location == other_location && matches(other_name) && !distinct {
                    return Err(format!(
                        "{id}: authentication schemes collide on {location} '{name}'"
                    ));
                }
            }
            let key = if location == "header" {
                "smithy.api#httpHeader"
            } else {
                "smithy.api#httpQuery"
            };
            for (field, member) in input["members"].as_object().into_iter().flatten() {
                if let Some(wire) = member["traits"][key].as_str()
                    && matches(if wire.is_empty() { field } else { wire })
                {
                    return Err(format!(
                        "{id}: authentication conflicts with input member '{field}' bound to {location} '{name}'"
                    ));
                }
            }
        }
        Ok(())
    }
}
