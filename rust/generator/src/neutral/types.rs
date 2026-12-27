use super::{ModelId, traits::effective};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) const UNIT: &str = "smithy.api#Unit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampFormat {
    DateTime,
    EpochSeconds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeutralType {
    Boolean,
    Integer,
    Long,
    BigInteger,
    Float,
    Double,
    BigDecimal,
    String,
    Bytes,
    Document,
    Timestamp(TimestampFormat),
    List(Box<Self>),
    Map(Box<Self>, Box<Self>),
    Optional(Box<Self>),
    ModelRef(ModelId),
}

impl NeutralType {
    pub fn optional(mut self) -> Self {
        while let Self::Optional(inner) = self {
            self = *inner;
        }
        Self::Optional(Box::new(self))
    }

    /// References in type order, including map keys before values.
    pub fn direct_refs(&self) -> Vec<&ModelId> {
        let mut refs = Vec::new();
        let mut pending = vec![self];
        while let Some(ty) = pending.pop() {
            match ty {
                Self::ModelRef(id) => refs.push(id),
                Self::Optional(inner) | Self::List(inner) => pending.push(inner),
                Self::Map(key, value) => {
                    pending.push(value);
                    pending.push(key);
                }
                _ => {}
            }
        }
        refs
    }
}

fn timestamp(member: &Value, shape: &Value) -> TimestampFormat {
    let format = |v: &Value| {
        v["traits"]
            .get("smithy.api#timestampFormat")
            .map(|f| f == "epoch-seconds")
    };
    if format(member).or_else(|| format(shape)).unwrap_or(false) {
        TimestampFormat::EpochSeconds
    } else {
        TimestampFormat::DateTime
    }
}

pub(super) fn scalar(shape: &Value) -> Option<NeutralType> {
    use NeutralType::*;
    Some(match shape["type"].as_str()? {
        "boolean" => Boolean,
        "byte" | "short" | "integer" => Integer,
        "long" => Long,
        "bigInteger" => BigInteger,
        "float" => Float,
        "double" => Double,
        "bigDecimal" => BigDecimal,
        "string" => String,
        "blob" => Bytes,
        "document" => Document,
        "timestamp" => Timestamp(timestamp(&Value::Null, shape)),
        _ => return None,
    })
}

/// Resolve one projected shape, retaining references to named models and aliases.
pub fn resolve_type(model: &Value, id: &str) -> Result<NeutralType, String> {
    Resolver::new(model).resolve(id)
}

/// Resolve a member with caller-selected optionality, honoring its timestamp
/// format before the target's format. Collection sparsity applies to values.
pub fn resolve_member_type(
    model: &Value,
    member: &Value,
    optional: bool,
) -> Result<NeutralType, String> {
    Resolver::new(model).member(member, optional)
}

pub(super) struct Resolver<'a> {
    pub model: &'a Value,
    pub pending: BTreeSet<ModelId>,
}

impl<'a> Resolver<'a> {
    pub fn new(model: &'a Value) -> Self {
        Self {
            model,
            pending: BTreeSet::new(),
        }
    }

    pub fn member(&mut self, member: &Value, optional: bool) -> Result<NeutralType, String> {
        let ty = self.target(member, &mut Vec::new())?;
        Ok(if optional { ty.optional() } else { ty })
    }

    pub fn resolve(&mut self, id: &str) -> Result<NeutralType, String> {
        self.shape(id, &Value::Null, &mut Vec::new())
    }

    fn target(&mut self, member: &Value, path: &mut Vec<ModelId>) -> Result<NeutralType, String> {
        let id = member["target"].as_str().ok_or("missing member target")?;
        self.shape(id, member, path)
    }

    fn shape(
        &mut self,
        id: &str,
        member: &Value,
        path: &mut Vec<ModelId>,
    ) -> Result<NeutralType, String> {
        use NeutralType::*;
        if id == UNIT {
            return Ok(String);
        }
        let shape = effective(self.model, id)?;
        let kind = shape["type"]
            .as_str()
            .ok_or_else(|| format!("unresolved model reference: {id}"))?;
        let id: ModelId = id.parse()?;
        if matches!(kind, "list" | "set" | "map") {
            if let Some(start) = path.iter().position(|p| p == &id) {
                return Err(super::validate::cycle(&path[start..]));
            }
            path.push(id);
            let slot = if kind == "map" { "value" } else { "member" };
            let sparse = [&*shape, member, &shape[slot]]
                .iter()
                .any(|v| v["traits"].get("smithy.api#sparse").is_some());
            let mut element = self.target(&shape[slot], path)?;
            if sparse {
                element = element.optional();
            }
            let result = if kind == "map" {
                Map(
                    Box::new(self.target(&shape["key"], path)?),
                    Box::new(element),
                )
            } else {
                List(Box::new(element))
            };
            path.pop();
            return Ok(result);
        }
        if let Some(primitive) = scalar(&shape) {
            if kind == "timestamp" {
                if id.namespace() != "smithy.api" {
                    self.pending.insert(id);
                }
                return Ok(Timestamp(timestamp(member, &shape)));
            } else if id.namespace() == "smithy.api" {
                return Ok(primitive);
            }
        } else if !matches!(kind, "structure" | "union" | "enum" | "intEnum") {
            return Err(format!("unexpected {kind} in data model: {id}"));
        }
        self.pending.insert(id.clone());
        Ok(ModelRef(id))
    }
}
