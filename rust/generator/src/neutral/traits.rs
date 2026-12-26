use super::ModelId;
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Numbers retain the exact decimal representation supplied by `serde_json`
/// with `arbitrary_precision`. Object keys sort independently of member order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmithyNodeValue {
    Null,
    Boolean(bool),
    String(String),
    Number(String),
    Array(Vec<Self>),
    Object(BTreeMap<String, Self>),
}

impl From<&Value> for SmithyNodeValue {
    fn from(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Boolean(*b),
            Value::String(s) => Self::String(s.clone()),
            Value::Number(n) => Self::Number(n.to_string()),
            Value::Array(values) => Self::Array(values.iter().map(Self::from).collect()),
            Value::Object(obj) => Self::Object(
                obj.iter()
                    .map(|(key, v)| (key.clone(), Self::from(v)))
                    .collect(),
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedTrait {
    pub value: SmithyNodeValue,
    /// Projected trait objects have no synthesis bit. Set this for generated
    /// applications or when an embedding host has additional provenance.
    pub synthetic: bool,
}

pub type Traits = BTreeMap<ModelId, AppliedTrait>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata<F = ()> {
    pub documentation: Option<String>,
    pub tags: Vec<String>,
    pub traits: Traits,
    pub feature: F,
}

impl<F: Default> Metadata<F> {
    pub(super) fn read(shape: &Value) -> Result<Self, String> {
        let traits = applied(shape)?;
        let documentation = shape["traits"]["smithy.api#documentation"]
            .as_str()
            .map(str::to_owned);
        let tags = shape["traits"]["smithy.api#tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        Ok(Self {
            documentation,
            tags,
            traits,
            feature: F::default(),
        })
    }
}

pub(super) fn applied(shape: &Value) -> Result<Traits, String> {
    shape["traits"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, node)| {
            Ok((
                id.parse()?,
                AppliedTrait {
                    value: node.into(),
                    synthetic: false,
                },
            ))
        })
        .collect()
}

/// Projections normally contain flattened applications. If a projection retains
/// mixins, combine inherited members first and let local applications win.
pub(crate) fn effective<'a>(model: &'a Value, id: &str) -> Result<Cow<'a, Value>, String> {
    fn expand<'a>(
        model: &'a Value,
        id: &str,
        stack: &mut Vec<String>,
    ) -> Result<Cow<'a, Value>, String> {
        let shape = &model["shapes"][id];
        let Some(mixins) = shape["mixins"].as_array() else {
            return Ok(Cow::Borrowed(shape));
        };
        if stack.iter().any(|parent| parent == id) {
            return Err(format!("cyclic mixin: {id}"));
        }
        stack.push(id.to_owned());
        let mut merged = shape.clone();
        merged["traits"] = json!({});
        merged["members"] = json!({});
        let mut inherited = Vec::new();
        for mixin in mixins {
            let target = mixin["target"]
                .as_str()
                .ok_or_else(|| format!("{id}: missing mixin target"))?;
            let parent = expand(model, target, stack)?;
            if parent.is_null() || parent["type"] != shape["type"] {
                return Err(format!("{id}: invalid mixin {target}"));
            }
            let local = parent["traits"]["smithy.api#mixin"]["localTraits"].as_array();
            for (key, value) in parent["traits"].as_object().into_iter().flatten() {
                if key != "smithy.api#mixin"
                    && !local.is_some_and(|ids| ids.iter().any(|v| v == key))
                {
                    merged["traits"][key] = value.clone();
                }
            }
            merge_members(&mut merged, &parent);
            inherited.push(parent);
        }
        stack.pop();
        for (key, value) in shape["traits"].as_object().into_iter().flatten() {
            merged["traits"][key] = value.clone();
        }
        merge_members(&mut merged, shape);
        for key in ["operations", "collectionOperations", "resources", "errors"] {
            let mut targets = std::collections::BTreeSet::new();
            let mut refs = vec![];
            for source in inherited.iter().map(|s| s.as_ref()).chain([shape]) {
                for link in source[key].as_array().into_iter().flatten() {
                    let target = link["target"]
                        .as_str()
                        .ok_or_else(|| format!("{id}: missing target in {key}"))?;
                    if targets.insert(target) {
                        refs.push(link.clone())
                    }
                }
            }
            if !refs.is_empty() {
                merged[key] = Value::Array(refs)
            }
        }
        for parent in inherited.iter().rev() {
            for key in [
                "input", "output", "version", "create", "put", "read", "list", "update", "delete",
            ] {
                if merged.get(key).is_none()
                    && let Some(value) = parent.get(key)
                {
                    merged[key] = value.clone();
                }
            }
        }
        if let Some(object) = merged.as_object_mut() {
            object.remove("mixins");
        }
        Ok(Cow::Owned(merged))
    }

    fn merge_members(merged: &mut Value, shape: &Value) {
        for (name, member) in shape["members"].as_object().into_iter().flatten() {
            let entry = &mut merged["members"][name];
            if let Some(target) = member.get("target") {
                entry["target"] = target.clone();
            }
            for (key, trait_value) in member["traits"].as_object().into_iter().flatten() {
                entry["traits"][key] = trait_value.clone();
            }
        }
    }
    expand(model, id, &mut Vec::new())
}
