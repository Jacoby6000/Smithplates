use super::traits::{applied, effective};
use super::types::{Resolver, UNIT, scalar};
use super::{
    AppliedTrait, EnumValue, Field, Metadata, Model, ModelId, ModelKind, NeutralType,
    OperationModel, PrimitiveLiteral, ServiceModel, SmithyNodeValue, System,
};
use crate::model::Service;
use serde_json::Value;

/// Lower a normalized projection, a service selection and its emission closure.
pub fn lower(model: &Value, services: &[Service], models: &[String]) -> Result<System, String> {
    lower_with(model, services, models, |_, _| {})
}

/// Attach typed feature metadata and contribute diagnostics before validation.
/// The callback sees the successfully lowered entities even on invalid input.
pub fn lower_with<M: Default, S: Default, O: Default>(
    model: &Value,
    services: &[Service],
    models: &[String],
    enrich: impl FnOnce(&mut System<M, S, O>, &mut Vec<String>),
) -> Result<System<M, S, O>, String> {
    let mut system = System::default();
    let mut resolver = Resolver::new(model);
    let mut errors = Vec::new();
    for id in models {
        match id.parse::<ModelId>() {
            Ok(key) => {
                if !system.selected.insert(key.clone()) {
                    errors.push(format!("duplicate model ID: {id}"));
                }
                resolver.pending.insert(key);
            }
            Err(error) => errors.push(error),
        }
    }
    for selection in services {
        match service(&mut resolver, selection, &mut errors) {
            Ok(service) => system.services.push(service),
            Err(error) => errors.push(format!("{}: {error}", selection.id)),
        }
    }
    // Named references end inline type resolution. Visit each definition once
    // so recursive data structures never recurse through the call stack.
    let mut visited = std::collections::BTreeSet::new();
    while let Some(id) = resolver.pending.pop_first() {
        if !visited.insert(id.clone()) {
            continue;
        }
        match definition(&mut resolver, &id, &mut errors) {
            Ok(model) => {
                system.models.insert(id, model);
            }
            Err(error) => errors.push(format!("{id}: {error}")),
        }
    }
    enrich(&mut system, &mut errors);
    system.check(errors)?;
    Ok(system)
}

fn error_targets(resolver: &mut Resolver<'_>, shape: &Value) -> Result<Vec<ModelId>, String> {
    let Some(errors) = shape.get("errors") else {
        return Ok(Vec::new());
    };
    errors
        .as_array()
        .ok_or("invalid errors list")?
        .iter()
        .map(|link| {
            let id: ModelId = link["target"]
                .as_str()
                .ok_or("missing error target")?
                .parse()?;
            if !resolver.model["shapes"][id.as_str()].is_null() {
                resolver.pending.insert(id.clone());
            }
            Ok(id)
        })
        .collect()
}

fn service<S: Default, O: Default>(
    resolver: &mut Resolver<'_>,
    selection: &Service,
    errors: &mut Vec<String>,
) -> Result<ServiceModel<S, O>, String> {
    let shape = effective(resolver.model, &selection.id)?;
    if shape["type"] != "service" {
        return Err("unresolved service".into());
    }
    let mut operations = Vec::new();
    for id in &selection.operations {
        match operation(resolver, id, errors) {
            Ok(op) => operations.push(op),
            Err(error) => errors.push(format!("{}: operation {id}: {error}", selection.id)),
        }
    }
    Ok(ServiceModel {
        id: selection.id.parse()?,
        meta: Metadata::read(&shape)?,
        version: shape["version"].as_str().map(str::to_owned),
        operations,
        errors: error_targets(resolver, &shape)?,
    })
}

fn operation<O: Default>(
    resolver: &mut Resolver<'_>,
    id: &str,
    errors: &mut Vec<String>,
) -> Result<OperationModel<O>, String> {
    let shape = effective(resolver.model, id)?;
    if shape["type"] != "operation" {
        return Err("unresolved operation".into());
    }
    let mut slot = |key: &str| {
        let member = shape.get(key)?;
        if member["target"] == UNIT {
            return None;
        }
        match resolver.member(member, false) {
            Ok(ty) => Some(ty),
            Err(error) => {
                errors.push(format!("{key} of operation {id}: {error}"));
                None
            }
        }
    };
    Ok(OperationModel {
        id: id.parse()?,
        meta: Metadata::read(&shape)?,
        input: slot("input"),
        output: slot("output"),
        errors: error_targets(resolver, &shape)?,
    })
}

fn definition<M: Default>(
    resolver: &mut Resolver<'_>,
    id: &ModelId,
    errors: &mut Vec<String>,
) -> Result<Model<M>, String> {
    let shape = effective(resolver.model, id.as_str())?;
    let kind = shape["type"].as_str().ok_or("unresolved model")?;
    let members = shape["members"].as_object().into_iter().flatten();
    let kind = match kind {
        "structure" | "union" => {
            let mut fields = Vec::new();
            for (name, member) in members {
                let optional = kind == "structure"
                    && (member["traits"].get("smithy.api#required").is_none()
                        || member["traits"].get("smithy.api#default").is_some());
                match resolver.member(member, optional) {
                    Ok(ty) => fields.push(Field {
                        name: name.clone(),
                        ty,
                        traits: applied(member)?,
                    }),
                    Err(e) => errors.push(format!("{id}${name}: {e}")),
                }
            }
            if kind == "structure" {
                ModelKind::Structure(fields)
            } else {
                ModelKind::Union(fields)
            }
        }
        "enum" | "intEnum" => {
            let integer = kind == "intEnum";
            let mut values = Vec::new();
            for (name, member) in members {
                let mut traits = applied(member)?;
                let key = "smithy.api#enumValue";
                let value = match member["traits"].get(key) {
                    Some(value) if integer => PrimitiveLiteral::Integer(
                        value
                            .as_i64()
                            .ok_or_else(|| format!("{name}: expected integer enum value"))?,
                    ),
                    Some(value) => PrimitiveLiteral::String(
                        value
                            .as_str()
                            .ok_or_else(|| format!("{name}: expected string enum value"))?
                            .to_owned(),
                    ),
                    None if integer => return Err(format!("{name}: missing integer enum value")),
                    None => {
                        traits.insert(
                            key.parse()?,
                            AppliedTrait {
                                value: SmithyNodeValue::String(name.clone()),
                                synthetic: true,
                            },
                        );
                        PrimitiveLiteral::String(name.clone())
                    }
                };
                values.push(EnumValue {
                    name: name.clone(),
                    value,
                    traits,
                });
            }
            values.sort_by(|a, b| a.name.cmp(&b.name));
            ModelKind::Enum {
                base: if integer {
                    NeutralType::Integer
                } else {
                    NeutralType::String
                },
                values,
            }
        }
        "list" | "map" | "set" => ModelKind::Alias(resolver.resolve(id.as_str())?),
        _ => ModelKind::Alias(scalar(&shape).ok_or_else(|| format!("unexpected {kind} model"))?),
    };
    Ok(Model {
        id: id.clone(),
        meta: Metadata::read(&shape)?,
        kind,
    })
}
