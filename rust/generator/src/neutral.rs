//! Language-independent model for a selection of projected Smithy shapes.
//!
//! `System::models` includes resolution-only aliases and referenced shapes. Use
//! `System::selected_models` for emission and `used_types` for direct imports.

mod lower;
mod traits;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use lower::{lower, lower_with};
pub(crate) use traits::effective;
pub use traits::{AppliedTrait, Metadata, SmithyNodeValue, Traits};
pub use types::{NeutralType, TimestampFormat, resolve_member_type, resolve_type};

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};
use std::{fmt, str::FromStr};

/// Absolute shape ID. Member names are stored on their owning shape.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelId(String);

impl ModelId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn namespace(&self) -> &str {
        crate::namespace(&self.0)
    }

    pub fn name(&self) -> &str {
        crate::name(&self.0)
    }
}

impl FromStr for ModelId {
    type Err = String;

    fn from_str(id: &str) -> Result<Self, Self::Err> {
        fn identifier(s: &str) -> bool {
            !s.is_empty()
                && !s.as_bytes()[0].is_ascii_digit()
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        }
        match id.split_once('#') {
            Some((ns, name)) if ns.split('.').all(identifier) && identifier(name) => {
                Ok(Self(id.to_owned()))
            }
            _ => Err(format!("invalid absolute Smithy shape ID '{id}'")),
        }
    }
}

impl fmt::Display for ModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Borrow<str> for ModelId {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: NeutralType,
    pub traits: Traits,
}

pub type Variant = Field;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrimitiveLiteral {
    String(String),
    Integer(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumValue {
    pub name: String,
    pub value: PrimitiveLiteral,
    pub traits: Traits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelKind {
    Structure(Vec<Field>),
    Union(Vec<Variant>),
    Enum {
        base: NeutralType,
        values: Vec<EnumValue>,
    },
    Alias(NeutralType),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model<M = ()> {
    pub id: ModelId,
    pub meta: Metadata<M>,
    pub kind: ModelKind,
}

pub type ModelSet<M = ()> = BTreeMap<ModelId, Model<M>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationModel<O = ()> {
    pub id: ModelId,
    pub meta: Metadata<O>,
    pub input: Option<NeutralType>,
    pub output: Option<NeutralType>,
    pub errors: Vec<ModelId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceModel<S = (), O = ()> {
    pub id: ModelId,
    pub meta: Metadata<S>,
    pub version: Option<String>,
    pub operations: Vec<OperationModel<O>>,
    pub errors: Vec<ModelId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct System<M = (), S = (), O = ()> {
    pub models: ModelSet<M>,
    pub selected: BTreeSet<ModelId>,
    pub services: Vec<ServiceModel<S, O>>,
}

impl<M, S, O> System<M, S, O> {
    pub fn resolve(&self, id: &str) -> Option<&Model<M>> {
        self.models.get(id)
    }

    pub fn selected_models(&self) -> impl Iterator<Item = &Model<M>> {
        self.selected.iter().filter_map(|id| self.models.get(id))
    }

    /// Follow outer aliases only. Containers and named structures end the lookup.
    pub fn underlying<'a>(&'a self, mut ty: &'a NeutralType) -> Result<&'a NeutralType, String> {
        let mut seen = BTreeSet::new();
        while let NeutralType::ModelRef(id) = ty {
            let Some(ModelKind::Alias(next)) = self.models.get(id).map(|m| &m.kind) else {
                break;
            };
            if !seen.insert(id) {
                return Err(format!("cyclic alias: {id}"));
            }
            ty = next;
        }
        Ok(ty)
    }
}

fn distinct<'a>(refs: impl IntoIterator<Item = &'a ModelId>) -> Vec<&'a ModelId> {
    let mut seen = BTreeSet::new();
    refs.into_iter().filter(|id| seen.insert(*id)).collect()
}

impl<M> Model<M> {
    /// First use in declaration order, without following references into other models.
    pub fn used_types(&self) -> Vec<&ModelId> {
        match &self.kind {
            ModelKind::Structure(fields) | ModelKind::Union(fields) => {
                distinct(fields.iter().flat_map(|field| field.ty.direct_refs()))
            }
            ModelKind::Alias(ty) => distinct(ty.direct_refs()),
            ModelKind::Enum { .. } => Vec::new(),
        }
    }
}

impl<O> OperationModel<O> {
    pub fn used_types(&self) -> Vec<&ModelId> {
        distinct(
            self.input
                .iter()
                .chain(&self.output)
                .flat_map(NeutralType::direct_refs)
                .chain(&self.errors),
        )
    }
}

impl<S, O> ServiceModel<S, O> {
    pub fn used_types(&self) -> Vec<&ModelId> {
        distinct(self.operations.iter().flat_map(OperationModel::used_types))
    }
}
