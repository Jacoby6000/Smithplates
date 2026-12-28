//! Python SQL row models, service protocols and standalone enums.

use crate::{View, external::Programs, name, namespace};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, hash_map::Entry};

mod operations;
mod shapes;
#[cfg(test)]
mod tests;

use operations::Operation;
pub(crate) use shapes::json_epoch_seconds;
use shapes::{Closure, Shapes, members};

/// A sibling module takes precedence over a Python namespace package.
pub(crate) fn enum_module(v: &View<'_>, class: &str) -> String {
    // Resolve Python keywords before adding the extension. Keep id.py:
    // id is a builtin, so it is legal in an import path.
    let module = v.strategy.member(class);
    match module.as_str() {
        "id_" if class.eq_ignore_ascii_case("id") => "id".into(),
        "models" => "models_enum".into(),
        "sqlite" | "postgres" if v.settings["sql"][&module]["enable"] == true => {
            format!("{module}_enum")
        }
        _ => module,
    }
}

/// Shared by services in one Python output plan. Package imports and operation
/// bindings still come from the individual service view.
pub(crate) struct Cache<'a> {
    shapes: &'a Value,
    tables: Option<Closure<'a>>,
    definitions: HashMap<(&'a str, bool), Definition>,
}

enum Definition {
    Structure(Model),
    Union(Union),
}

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
struct Models<'a> {
    imports: Imports,
    aliases: BTreeSet<String>,
    unions: Vec<&'a Union>,
    structures: Vec<&'a Model>,
    validators: Vec<String>,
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

struct LocalImport {
    class: Option<String>,
    models: BTreeSet<String>,
}

crate::expose!(Models<'_> { imports, aliases, unions, structures, validators });
crate::expose!(Protocol<'_> { imports, service, results, operations });
crate::expose!(Imports {
    dataclass,
    datetime,
    decimal,
    protocol,
    local
});
crate::expose!(LocalImport { class, models });
crate::expose!(Union { name, variants });
crate::expose!(Model { name, fields });
crate::expose!(Field { name, ty });
crate::expose!(Operation {
    name,
    parameters,
    response
});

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
                let module = enum_module(v, class);
                local.insert(
                    format!("{}.{module}", v.package),
                    LocalImport {
                        class: Some(class.to_owned()),
                        models: BTreeSet::new(),
                    },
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
                    LocalImport {
                        class: None,
                        models,
                    },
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

impl<'a> Cache<'a> {
    pub(crate) fn new(model: &'a Value) -> Self {
        Self {
            shapes: &model["shapes"],
            tables: None,
            definitions: HashMap::new(),
        }
    }

    pub(crate) fn render(
        &mut self,
        v: &View<'_>,
        programs: &mut Programs,
    ) -> Result<String, String> {
        let ops = operations::ordered(v);
        let shapes = Shapes::collect(self.shapes, &mut self.tables, v.service, &ops)?;
        let body = match v.template {
            "models/models.ssp" => {
                // Direct service shapes use declaration order and Smithy timestamps.
                // Other services can use the same ID as a SQL row.
                let keys = shapes
                    .models
                    .iter()
                    .map(|&id| (id, shapes.direct.contains(id)));
                for (id, direct) in keys.clone() {
                    if let Entry::Vacant(slot) = self.definitions.entry((id, direct)) {
                        let model = shapes::model(v, id, direct)?;
                        slot.insert(if v.shape(id)["type"] == "union" {
                            Definition::Union(Union::from_model(model))
                        } else {
                            Definition::Structure(model)
                        });
                    }
                }
                let mut structures = Vec::new();
                let mut unions = Vec::new();
                for key in keys {
                    match &self.definitions[&key] {
                        Definition::Union(u) => unions.push(u),
                        Definition::Structure(m) => structures.push(m),
                    }
                }
                let types = structures
                    .iter()
                    .copied()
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
                if imports.dataclass && shapes.aliases.contains("dataclass") {
                    return Err("SQL UUID alias shadows dataclass decorator".into());
                }
                let validators = if unions.is_empty() {
                    Vec::new()
                } else {
                    let names = shapes
                        .models
                        .iter()
                        .chain(&shapes.enums)
                        .map(|id| name(id))
                        .chain(shapes.aliases.iter().map(String::as_str))
                        .chain(
                            unions
                                .iter()
                                .flat_map(|u| &u.variants)
                                .map(|m| m.name.as_str()),
                        );
                    let mut exports = BTreeSet::new();
                    for symbol in names {
                        if !exports.insert(symbol.to_owned()) {
                            return Err(format!(
                                "duplicate SQL model export {symbol} in {}",
                                v.service
                            ));
                        }
                    }
                    crate::sql_repo::union_validators(v, &shapes.models, exports, programs)?
                };
                let page = Models {
                    imports,
                    validators,
                    aliases: shapes.aliases,
                    unions,
                    structures,
                };
                programs.page(v, "sql_models/models.py.askama", &page)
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
                let page = Protocol {
                    imports,
                    service: name(v.service),
                    results,
                    operations,
                };
                programs.page(v, "sql_models/protocol.py.askama", &page)
            }
            template => return Err(format!("unsupported SQL model template: {template}")),
        }?;
        Ok(format!(
            "{} Generated from {} by sql-service-codegen. Do not edit by hand.\n{}\n",
            v.strategy.comment_prefix,
            v.service,
            body.trim()
        ))
    }

    /// Enum artifacts live directly under the Smithy namespace, outside the SQL deck.
    pub(crate) fn enums(
        &mut self,
        v: &View<'_>,
        programs: &mut Programs,
    ) -> Result<Vec<(String, String)>, String> {
        let shapes = Shapes::collect(
            self.shapes,
            &mut self.tables,
            v.service,
            &operations::ordered(v),
        )?;
        enum_artifacts(v, shapes, programs)
    }
}

#[derive(Template)]
#[template(path = "sql_models/enum.py.askama", escape = "none")]
struct Enum<'a> {
    name: &'a str,
    base: &'static str,
    values: BTreeMap<&'a str, String>,
}

crate::expose!(Enum<'_> { name, base, values });

fn string_literal(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("\r\n", "\\n")
        .replace(['\r', '\n'], "\\n");
    format!("\"{escaped}\"")
}

fn enum_artifacts(
    v: &View<'_>,
    shapes: Shapes<'_>,
    programs: &mut Programs,
) -> Result<Vec<(String, String)>, String> {
    let ns = namespace(v.service).replace('.', "/");
    let mut ids: Vec<_> = shapes.enums.into_iter().collect();
    ids.sort_by_key(|id| v.shape(id)["type"] == "intEnum");
    ids.into_iter()
        .map(|id| {
            let shape = v.shape(id);
            if name(id) != "id" && v.strategy.class(name(id)) != name(id) {
                return Err(format!("SQL enum {id} uses a reserved Python class name"));
            }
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
            let page = Enum {
                name: name(id),
                base,
                values,
            };
            let content = programs.page(v, "sql_models/enum.py.askama", &page)?;
            let path = format!("{ns}/{}.py", enum_module(v, name(id)));
            Ok((path, format!("{}\n", content.trim_end())))
        })
        .collect()
}
