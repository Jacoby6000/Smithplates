//! TypeScript HTTP model deck.

use crate::{View, model, name};
use askama::Template;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

#[cfg(test)]
mod tests;
mod types;
use types::{Import, MemberType, imports};

const PROBLEM: &str = "HttpProblem";

#[derive(Template)]
#[template(path = "ts_models/http_problem.ts", escape = "none")]
struct HttpProblem {
    class: &'static str,
}

#[derive(Template)]
#[template(path = "ts_models/structure.ts", escape = "none")]
struct Structure<'a> {
    class: String,
    imports: Vec<Import<'a>>,
    problem: bool,
    fields: Vec<Field<'a>>,
}

struct Field<'a> {
    name: &'a str,
    optional: bool,
    ty: String,
}

#[derive(Template)]
#[template(path = "ts_models/union.ts", escape = "none")]
struct Union<'a> {
    class: String,
    imports: Vec<Import<'a>>,
    variants: Vec<Variant<'a>>,
}

struct Variant<'a> {
    class: String,
    name: &'a str,
    ty: String,
}

#[derive(Template)]
#[template(path = "ts_models/enum.ts", escape = "none")]
struct Enumeration<'a> {
    class: String,
    values: BTreeMap<&'a str, String>,
}

fn emit(template: impl Template) -> Result<String, String> {
    let mut output = template.render().map_err(|e| e.to_string())?;
    output.push('\n');
    Ok(output)
}

pub fn render(v: &View<'_>) -> Result<String, String> {
    match v.template {
        "models/index.ssp" => return Ok(include_str!("../templates/ts_models/index.ts").into()),
        "models/http_problem.ssp" => return emit(HttpProblem { class: PROBLEM }),
        "models/structure.ssp" | "models/union.ssp" | "models/enum.ssp" => {}
        other => return Err(format!("unsupported TypeScript model template: {other}")),
    }
    let id = v
        .subject
        .ok_or_else(|| format!("{} requires a model", v.template))?;
    let shape = v.shape(id);
    let class = v.strategy.class(name(id));
    let empty = Map::new();
    let members = match shape.get("members") {
        Some(value) => value
            .as_object()
            .ok_or_else(|| format!("{id}: invalid members"))?,
        None => &empty,
    };
    match (v.template, shape["type"].as_str()) {
        ("models/enum.ssp", Some(kind @ ("enum" | "intEnum"))) => {
            enumeration(id, class, kind, members)
        }
        ("models/structure.ssp", Some("structure")) => structure(v, id, class, members),
        ("models/union.ssp", Some("union")) => union(v, id, class, members),
        _ => Err(format!(
            "{id}: expected a matching model for {}",
            v.template
        )),
    }
}

fn enumeration(
    id: &str,
    class: String,
    kind: &str,
    members: &Map<String, Value>,
) -> Result<String, String> {
    if members.is_empty() {
        return Err(format!("{id}: {kind} requires at least one member"));
    }
    let mut values = BTreeMap::new();
    for (key, member) in members {
        if member["target"] != "smithy.api#Unit" {
            return Err(format!(
                "{id}${key}: {kind} members must target smithy.api#Unit"
            ));
        }
        let value = member["traits"].get("smithy.api#enumValue");
        let literal = match (kind, value) {
            ("enum", None) => string_literal(key),
            ("enum", Some(Value::String(text))) => string_literal(text),
            ("intEnum", Some(n)) => n
                .as_i64()
                .and_then(|i| i32::try_from(i).ok())
                .ok_or_else(|| format!("{id}${key}: invalid intEnum value"))?
                .to_string(),
            _ => return Err(format!("{id}${key}: invalid {kind} value")),
        };
        values.insert(key.as_str(), literal);
    }
    emit(Enumeration { class, values })
}

fn structure(
    v: &View<'_>,
    id: &str,
    class: String,
    members: &Map<String, Value>,
) -> Result<String, String> {
    let mut fields = Vec::new();
    let mut refs = Vec::new();
    let problem = error_problem(v, id)?;
    if let Some(trait_value) = problem {
        for key in ["type", "title", "detail"] {
            if members.contains_key(key)
                || (key == "detail" && trait_value[key].as_str().is_none_or(str::is_empty))
            {
                continue;
            }
            fields.push(Field {
                name: key,
                optional: true,
                ty: "string | null".into(),
            });
        }
    }
    for (key, member) in members {
        let optional = member["traits"].get("smithy.api#required").is_none()
            || member["traits"].get("smithy.api#default").is_some();
        let ty =
            MemberType::resolve(v, member, &mut refs).map_err(|e| format!("{id}${key}: {e}"))?;
        fields.push(Field {
            name: key,
            optional,
            ty: ty.render(v, &[], optional),
        });
    }
    let mut imports = imports(v, id, refs, None);
    if problem.is_some() {
        imports.insert(0, Import::problem(v));
    }
    emit(Structure {
        class,
        imports,
        problem: problem.is_some(),
        fields,
    })
}

fn union(
    v: &View<'_>,
    id: &str,
    class: String,
    members: &Map<String, Value>,
) -> Result<String, String> {
    if members.is_empty() {
        return Err(format!("{id}: union requires at least one member"));
    }
    let mut refs = Vec::new();
    let mut locals = HashSet::from([class.clone()]);
    let mut resolved = Vec::new();
    for (key, member) in members {
        let mut suffix = key.clone();
        if let Some(first) = suffix.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let variant = format!("{class}{suffix}");
        locals.insert(variant.clone());
        let ty =
            MemberType::resolve(v, member, &mut refs).map_err(|e| format!("{id}${key}: {e}"))?;
        resolved.push((variant, key.as_str(), ty));
    }
    let imports = imports(v, id, refs, Some(locals));
    let variants = resolved
        .into_iter()
        .map(|(class, name, ty)| Variant {
            class,
            name,
            ty: ty.render(v, &imports, false),
        })
        .collect();
    emit(Union {
        class,
        imports,
        variants,
    })
}

fn string_literal(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("\r\n", "\\n")
        .replace(['\r', '\n'], "\\n");
    format!("\"{escaped}\"")
}

// The planner validates error traits and status codes before rendering. Model
// jobs share the first service's view, even for errors owned by other services.
fn error_problem<'a>(v: &'a View<'_>, id: &str) -> Result<Option<&'a Value>, String> {
    let Some(problem) = v.shape(id)["traits"].get("smithplates.codegen.http#httpProblem") else {
        return Ok(None);
    };
    for key in ["type", "detail"] {
        if problem.get(key).is_some_and(|s| !s.is_string()) {
            return Err(format!("{id}: @httpProblem {key} must be a string"));
        }
    }
    let declared = |service: &str, operations: &[String]| {
        std::iter::once(service)
            .chain(operations.iter().map(String::as_str))
            .any(|owner| {
                v.shape(owner)["errors"]
                    .as_array()
                    .is_some_and(|errors| errors.iter().any(|e| e["target"] == id))
            })
    };
    let bound = declared(v.service, v.operations)
        || model::services(v.model, model::HTTP)?
            .iter()
            .any(|s| declared(&s.id, &s.operations));
    Ok(bound.then_some(problem))
}
