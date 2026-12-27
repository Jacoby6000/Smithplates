//! TypeScript HTTP model deck.

use crate::{View, external::Programs, model, name};
use askama::Template;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

#[cfg(test)]
mod tests;
mod types;
use types::{Import, MemberType, imports};

const PROBLEM: &str = "HttpProblem";

#[derive(Template)]
#[template(path = "ts_models/index.ts", escape = "none")]
struct Index;

crate::expose!(Index {});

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

crate::expose!(HttpProblem { class });
crate::expose!(Structure<'_> { class, imports, problem, fields });
crate::expose!(Field<'_> { name, optional, ty });
crate::expose!(Union<'_> { class, imports, variants });
crate::expose!(Variant<'_> { class, name, ty });
crate::expose!(Enumeration<'_> { class, values });

fn text(mut output: String) -> String {
    output.push('\n');
    output
}

pub fn render(v: &View<'_>, programs: &mut Programs) -> Result<String, String> {
    match v.template {
        "models/index.ssp" => return programs.page(v, "ts_models/index.ts", &Index).map(text),
        "models/http_problem.ssp" => {
            return programs
                .page(
                    v,
                    "ts_models/http_problem.ts",
                    &HttpProblem { class: PROBLEM },
                )
                .map(text);
        }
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
            let page = enumeration(id, class, kind, members)?;
            programs.page(v, "ts_models/enum.ts", &page)
        }
        ("models/structure.ssp", Some("structure")) => {
            let page = structure(v, id, class, members)?;
            programs.page(v, "ts_models/structure.ts", &page)
        }
        ("models/union.ssp", Some("union")) => {
            let page = union(v, id, class, members)?;
            programs.page(v, "ts_models/union.ts", &page)
        }
        _ => Err(format!(
            "{id}: expected a matching model for {}",
            v.template
        )),
    }
    .map(text)
}

fn enumeration<'a>(
    id: &str,
    class: String,
    kind: &str,
    members: &'a Map<String, Value>,
) -> Result<Enumeration<'a>, String> {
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
    Ok(Enumeration { class, values })
}

fn structure<'a>(
    v: &'a View<'_>,
    id: &str,
    class: String,
    members: &'a Map<String, Value>,
) -> Result<Structure<'a>, String> {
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
    Ok(Structure {
        class,
        imports,
        problem: problem.is_some(),
        fields,
    })
}

fn union<'a>(
    v: &'a View<'_>,
    id: &str,
    class: String,
    members: &'a Map<String, Value>,
) -> Result<Union<'a>, String> {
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
    Ok(Union {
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
