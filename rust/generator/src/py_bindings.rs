//! Service-scoped Python HTTP response and authentication tables.

mod auth;
pub(crate) mod response;
#[cfg(test)]
mod tests;

use crate::{View, external::Programs, name};
use askama::Template;
use auth::{Auth, SchemeLiterals, ServiceAuth};
use response::Variant;
use serde_json::Value;
use std::collections::BTreeMap;

// The client uses "__empty__" for Unit and @emptySuccess, even alongside a model.
pub(crate) fn response_key<'a>(v: &View<'_>, id: &'a str) -> &'a str {
    let key = name(id);
    if v.role == "client" && key == "__empty__" {
        id
    } else {
        key
    }
}

#[derive(Template)]
#[template(path = "py_bindings/operation_bindings.py", escape = "none")]
struct Bindings {
    runtime: String,
    client: bool,
    schemes: Vec<SchemeLiterals>,
    websocket_auth: bool,
    authentication: Vec<Group<Auth>>,
    responses: Vec<Group<Vec<Variant>>>,
}

crate::expose!(Bindings {
    runtime,
    client,
    schemes,
    websocket_auth,
    authentication,
    responses
});

struct Group<T> {
    keys: Vec<String>,
    binding: T,
}

impl<T> Group<T> {
    fn formatted_keys(&self) -> String {
        string_tuple(&self.keys, 8)
    }
}

crate::expose!(Group<Auth> { binding } computed { formatted_keys: Text });
crate::expose!(Group<Vec<Variant>> { binding } computed { formatted_keys: Text });

fn groups<T>(bindings: BTreeMap<T, Vec<String>>) -> Vec<Group<T>> {
    let mut groups: Vec<_> = bindings
        .into_iter()
        .map(|(binding, keys)| Group { binding, keys })
        .collect();
    groups.sort_by(|a, b| a.keys[0].cmp(&b.keys[0]));
    groups
}

fn literal(value: &str) -> String {
    Value::String(value.replace("\r\n", "\n").replace('\r', "\n")).to_string()
}

fn optional_literal(value: &Option<String>) -> String {
    value.as_deref().map_or_else(|| "None".into(), literal)
}

fn string_tuple(values: &[String], indent: usize) -> String {
    match values {
        [] => "()".into(),
        [one] => format!("({},)", literal(one)),
        _ => {
            let pad = " ".repeat(indent);
            let entries = values
                .iter()
                .map(|s| format!("{pad}    {},\n", literal(s)))
                .collect::<String>();
            format!("(\n{entries}{pad})")
        }
    }
}

fn runtime_module(v: &View<'_>) -> String {
    v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split(['.', '/'])
        .filter(|s| !s.is_empty())
        .chain(["smithplates", "codegen"])
        .collect::<Vec<_>>()
        .join(v.strategy.separator())
}

pub fn render(v: &View<'_>, programs: &mut Programs) -> Result<String, String> {
    let client = match v.role {
        "client" => true,
        "server" => false,
        role => return Err(format!("unsupported Python HTTP binding role: {role}")),
    };
    let service = v.shape(v.service);
    let http = service["traits"]
        .get("smithplates.codegen.http#httpService")
        .ok_or_else(|| format!("{}: service is missing @httpService", v.service))?;
    if let Some(format) = http.get("serialization")
        && format != "json"
    {
        return Err(format!(
            "{}: unsupported @httpService serialization '{format}'",
            v.service
        ));
    }
    let auth = ServiceAuth::extract(v)?;
    let service_errors = response::errors(v, service)?;
    let mut websocket_auth = false;
    let mut authentication = BTreeMap::new();
    let mut responses = BTreeMap::new();
    let mut owners = BTreeMap::new();

    // The service view flattens route groups in tag order before grouping aliases.
    let mut operations = v.operations.iter().collect::<Vec<_>>();
    operations.sort_by_cached_key(|id| {
        let tag = v.shape(id)["traits"]["smithy.api#tags"][0]
            .as_str()
            .unwrap_or("default");
        (tag, name(id))
    });
    for id in operations {
        let op = v.shape(id);
        let websocket = op["traits"]
            .get("smithplates.codegen.http#websocket")
            .is_some();
        let mut keys = vec![v.strategy.function(name(id))];
        if keys[0] != name(id) {
            keys.push(name(id).to_owned());
        }
        if client {
            for key in &keys {
                if let Some(previous) = owners.insert(key.clone(), id) {
                    return Err(format!(
                        "{}: ambiguous Python operation key '{key}' for {previous} and {id}",
                        v.service
                    ));
                }
            }
        }
        let binding = auth.operation(v, id, op)?;
        if !auth.schemes.is_empty() {
            websocket_auth |= websocket && binding.authenticated();
            authentication
                .entry(binding)
                .or_insert_with(Vec::new)
                .extend_from_slice(&keys);
        }
        let variants = response::variants(v, id, op, websocket, &service_errors)?;
        responses
            .entry(variants)
            .or_insert_with(Vec::new)
            .extend(keys);
    }
    let bindings = Bindings {
        runtime: runtime_module(v),
        client,
        schemes: auth.schemes.iter().map(|s| s.literals(client)).collect(),
        websocket_auth,
        authentication: groups(authentication),
        responses: groups(responses),
    };
    programs.page(v, "py_bindings/operation_bindings.py", &bindings)
}
