//! Python SQL row models, service protocols and standalone enums.

use crate::{View, name, namespace};
use askama::Template;
use std::collections::{BTreeMap, BTreeSet};

mod operations;
mod shapes;
#[cfg(test)]
mod tests;

use operations::Operation;
use shapes::{Shapes, members};

struct Field {
    name: String,
    ty: String,
}

struct Model {
    name: String,
    fields: Vec<Field>,
}

struct Union {
    name: String,
    variants: Vec<Model>,
}

impl Union {
    fn from_model(model: Model) -> Self {
        let variants = model
            .fields
            .into_iter()
            .map(|field| {
                let mut suffix = field.name.clone();
                if let Some(first) = suffix.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                Model {
                    name: format!("{}{suffix}", model.name),
                    fields: vec![field],
                }
            })
            .collect();
        Self {
            name: model.name,
            variants,
        }
    }
}

#[derive(Template)]
#[template(path = "sql_models/models.py.askama", escape = "none")]
struct Models {
    imports: Imports,
    aliases: BTreeSet<String>,
    unions: Vec<Union>,
    structures: Vec<Model>,
}

#[derive(Template)]
#[template(path = "sql_models/protocol.py.askama", escape = "none")]
struct Protocol<'a> {
    imports: Imports,
    service: &'a str,
    results: Vec<Model>,
    operations: Vec<Operation>,
}

struct Imports {
    dataclass: bool,
    datetime: bool,
    decimal: bool,
    protocol: bool,
    local: BTreeMap<String, LocalImport>,
}

enum LocalImport {
    Enum(String),
    Models(BTreeSet<String>),
}

impl Imports {
    fn new<'a>(
        v: &View<'_>,
        shapes: &Shapes<'_>,
        types: impl Iterator<Item = &'a str>,
        dataclass: bool,
        protocol: bool,
    ) -> Self {
        let used = types
            .flat_map(|ty| ty.split(['[', ']', ',', ' ', '|']))
            .collect::<BTreeSet<_>>();
        let mut local = BTreeMap::new();
        for &id in &shapes.enums {
            let class = name(id);
            if used.contains(class) {
                let module = v.strategy.file(class);
                local.insert(
                    format!("{}.{}", v.package, module.trim_end_matches(".py")),
                    LocalImport::Enum(class.to_owned()),
                );
            }
        }
        if protocol {
            let models = shapes
                .models
                .iter()
                .map(|id| name(id))
                .chain(shapes.aliases.iter().map(String::as_str))
                .filter(|class| used.contains(class))
                .map(str::to_owned)
                .collect::<BTreeSet<_>>();
            if !models.is_empty() {
                let module = v.strategy.member(name(v.service));
                local.insert(
                    format!("{}.models.{module}_models", v.package),
                    LocalImport::Models(models),
                );
            }
        }
        Self {
            dataclass,
            datetime: used.contains("datetime"),
            decimal: used.contains("Decimal"),
            protocol,
            local,
        }
    }
}

pub fn render(v: &View<'_>) -> Result<String, String> {
    let ops = operations::ordered(v);
    let shapes = Shapes::collect(v, &ops)?;
    let body = match v.template {
        "models/models.ssp" => {
            let mut structures = Vec::new();
            let mut unions = Vec::new();
            for &id in &shapes.models {
                let model = shapes::model(v, id, shapes.direct.contains(id))?;
                if v.shape(id)["type"] == "union" {
                    unions.push(Union::from_model(model));
                } else {
                    structures.push(model);
                }
            }
            let types = structures
                .iter()
                .chain(unions.iter().flat_map(|u| &u.variants))
                .flat_map(|m| &m.fields)
                .map(|field| field.ty.as_str());
            let imports = Imports::new(
                v,
                &shapes,
                types,
                !structures.is_empty() || !unions.is_empty(),
                false,
            );
            Models {
                imports,
                aliases: shapes.aliases,
                unions,
                structures,
            }
            .render()
        }
        "service_protocol.ssp" => {
            if ops.is_empty() {
                return Err(format!("SQL service {} has no operations", v.service));
            }
            let mut results = Vec::new();
            let mut operations = Vec::new();
            for id in ops {
                let (operation, result) = operations::derive(v, id)?;
                operations.push(operation);
                results.extend(result);
            }
            results.sort_by(|a, b| a.name.cmp(&b.name));
            let types = operations
                .iter()
                .flat_map(|op| {
                    op.parameters
                        .iter()
                        .map(|p| p.ty.as_str())
                        .chain([op.response.as_str()])
                })
                .chain(
                    results
                        .iter()
                        .flat_map(|m| &m.fields)
                        .map(|field| field.ty.as_str()),
                );
            let imports = Imports::new(v, &shapes, types, !results.is_empty(), true);
            Protocol {
                imports,
                service: name(v.service),
                results,
                operations,
            }
            .render()
        }
        template => return Err(format!("unsupported SQL model template: {template}")),
    }
    .map_err(|error| error.to_string())?;
    Ok(format!(
        "{} Generated from {} by sql-service-codegen. Do not edit by hand.\n{}\n",
        v.strategy.comment_prefix,
        v.service,
        body.trim()
    ))
}

#[derive(Template)]
#[template(path = "sql_models/enum.py.askama", escape = "none")]
struct Enum<'a> {
    name: &'a str,
    base: &'static str,
    values: BTreeMap<&'a str, String>,
}

fn string_literal(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("\r\n", "\\n")
        .replace(['\r', '\n'], "\\n");
    format!("\"{escaped}\"")
}

/// Enum artifacts live directly under the Smithy namespace, outside the SQL deck.
pub fn enums(v: &View<'_>) -> Result<Vec<(String, String)>, String> {
    let shapes = Shapes::collect(v, &operations::ordered(v))?;
    let ns = namespace(v.service).replace('.', "/");
    let mut ids: Vec<_> = shapes.enums.into_iter().collect();
    ids.sort_by_key(|id| v.shape(id)["type"] == "intEnum");
    ids.into_iter()
        .map(|id| {
            let shape = v.shape(id);
            let integer = shape["type"] == "intEnum";
            let mut values = BTreeMap::new();
            for (key, member) in members(shape) {
                let value = &member["traits"]["smithy.api#enumValue"];
                let literal = if integer {
                    value
                        .as_i64()
                        .and_then(|i| i32::try_from(i).ok())
                        .ok_or_else(|| format!("invalid intEnum value for {id}${key}"))?
                        .to_string()
                } else {
                    string_literal(value.as_str().unwrap_or(key))
                };
                values.insert(key, literal);
            }
            let base = if integer { "IntEnum" } else { "StrEnum" };
            let content = Enum {
                name: name(id),
                base,
                values,
            }
            .render()
            .map_err(|e| e.to_string())?;
            let path = format!("{ns}/{}", v.strategy.file(name(id)));
            Ok((path, format!("{}\n", content.trim_end())))
        })
        .collect()
}
