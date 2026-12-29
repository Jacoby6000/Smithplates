//! Static view schema. A field's type and the projection that supplies its
//! value live together; checking never samples a list or unwraps an option.
use super::{Result, Term, View, sql};
use crate::{name, namespace};
use serde_json::Value as Json;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Type {
    Text,
    Bool,
    Int,
    Service,
    Operation,
    Model,
    Field,
    Trait,
    Node,
    Protocol,
    Method,
    Parameter,
    ResultModel,
    Import,
    Loop,
    Record(&'static super::record::Definition),
    Pair(&'static Type, &'static Type),
    List(&'static Type),
    Optional(&'static Type),
}

impl Type {
    pub fn scalar(self) -> bool {
        matches!(self, Self::Text | Self::Bool | Self::Int)
    }
}

#[derive(Clone)]
pub(crate) enum Data<'a> {
    Text(Rc<str>),
    Bool(bool),
    Int(u64),
    Shape(&'a str),
    Member(&'a str, &'a Json),
    Field(Field<'a>),
    Node(&'a Json),
    Protocol(Rc<sql::Protocol>),
    Method(Rc<sql::Method>),
    Parameter(Rc<sql::Parameter>),
    ResultModel(Rc<sql::ResultModel>),
    Import(Rc<sql::Import>),
    Loop(usize, usize),
    Record(&'a dyn super::record::Access),
    Pair(Rc<(Self, Self)>),
    List(Rc<[Self]>),
    Optional(Option<Rc<Self>>),
}

impl<'a> Data<'a> {
    pub fn text(s: impl Into<Rc<str>>) -> Self {
        Self::Text(s.into())
    }
    pub fn optional(value: Option<Self>) -> Self {
        Self::Optional(value.map(Rc::new))
    }
    pub fn list(values: impl Iterator<Item = Self>) -> Self {
        Self::List(values.collect())
    }

    pub fn append_to(&self, out: &mut String) {
        use std::fmt::Write;
        match self {
            Self::Text(s) => out.push_str(s),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Int(i) => write!(out, "{i}").unwrap(),
            _ => unreachable!("checked scalar"),
        }
    }

    pub fn as_str(&self) -> &str {
        let Self::Text(s) = self else {
            unreachable!("checked text")
        };
        s
    }

    fn id(&self) -> &'a str {
        match self {
            Self::Shape(id) | Self::Member(id, _) => id,
            Self::Field(f) => f.name,
            _ => unreachable!("checked identifier"),
        }
    }

    pub fn node(&self, v: &'a View<'a>) -> &'a Json {
        match self {
            Self::Shape(id) => v.shape(id),
            Self::Field(f) => f.node,
            Self::Member(_, m) | Self::Node(m) => m,
            _ => unreachable!("checked node"),
        }
    }

    fn field(&self) -> Field<'a> {
        let Self::Field(f) = self else {
            unreachable!("checked field")
        };
        *f
    }

    fn position(&self) -> (usize, usize) {
        let Self::Loop(i, len) = *self else {
            unreachable!("checked loop")
        };
        (i, len)
    }
}

fn entries(value: &Json) -> Data<'_> {
    Data::list(
        value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, val)| Data::Member(key, val)),
    )
}

fn model_ref(reference: &Json) -> Data<'_> {
    Data::optional(
        reference["target"]
            .as_str()
            .filter(|id| *id != "smithy.api#Unit")
            .map(Data::Shape),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct Field<'a> {
    name: &'a str,
    node: &'a Json,
    kind: &'a str,
}

impl<'a> Field<'a> {
    fn all(model: &'a Json) -> Data<'a> {
        let kind = model["type"].as_str().unwrap_or_default();
        let mut members: Vec<_> = model["members"].as_object().into_iter().flatten().collect();
        if matches!(kind, "enum" | "intEnum") {
            members.sort_by_key(|(name, _)| *name);
        }
        Data::list(
            members
                .into_iter()
                .map(|(name, node)| Data::Field(Self { name, node, kind })),
        )
    }

    fn optional(self) -> bool {
        let traits = &self.node["traits"];
        self.kind == "structure"
            && (traits.get("smithy.api#required").is_none()
                || traits.get("smithy.api#default").is_some()
                || traits.get("smithy.api#clientOptional").is_some())
    }

    fn wire(self) -> Data<'a> {
        let traits = &self.node["traits"];
        match self.kind {
            "enum" => Data::text(traits["smithy.api#enumValue"].as_str().unwrap_or(self.name)),
            "intEnum" => Data::text(traits["smithy.api#enumValue"].to_string()),
            _ => Data::text(traits["smithy.api#jsonName"].as_str().unwrap_or(self.name)),
        }
    }

    fn target(self) -> &'a str {
        self.node["target"].as_str().unwrap_or("smithy.api#Unit")
    }

    fn ty(self, v: &View<'_>) -> String {
        let target = match self.kind {
            "intEnum" => "smithy.api#Integer",
            "enum" => "smithy.api#String",
            _ if self.target() == "smithy.api#Unit" => "smithy.api#String",
            _ => self.target(),
        };
        v.strategy.render_type(v.model, target, self.optional())
    }
}

/// Only these two properties affect which neutral roots type-check.
#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) struct Bindings {
    subject: Option<Type>,
    protocol: bool,
}

impl Bindings {
    pub fn new(v: &View<'_>) -> Self {
        Self {
            subject: v.subject.map(|id| {
                if v.shape(id)["type"] == "operation" {
                    Type::Operation
                } else {
                    Type::Model
                }
            }),
            protocol: sql::available(v),
        }
    }
}

pub(super) fn root(bindings: Bindings, var: &str) -> Result<Term> {
    use Type::*;
    Ok(match var {
        "sql_protocol" if bindings.protocol => Term::new(Protocol, |v, _| {
            sql::build(v).map(|p| Data::Protocol(p.into()))
        }),
        "service" => Term::new(Service, |v, _| Ok(Data::Shape(v.service))),
        "operations" => Term::new(List(&Operation), |v, _| {
            Ok(Data::list(v.operations.iter().map(|s| Data::Shape(s))))
        }),
        "models" => Term::new(List(&Model), |v, _| {
            Ok(Data::list(v.models.iter().map(|s| Data::Shape(s))))
        }),
        "model" | "operation" | "subject" => {
            let ty = bindings
                .subject
                .ok_or_else(|| format!("`{var}` requires a single model or operation binding"))?;
            if (var == "model" && ty != Model) || (var == "operation" && ty != Operation) {
                return Err(format!("`{var}` is unavailable for a {ty:?} binding"));
            }
            Term::new(ty, |v, _| {
                Ok(Data::Shape(v.subject.expect("checked subject")))
            })
        }
        "tag" => Term::new(Optional(&Text), |v, _| {
            Ok(Data::optional(v.tag.map(Data::text)))
        }),
        "language" => Term::new(Text, |v, _| Ok(Data::text(v.language))),
        "package" => Term::new(Text, |v, _| Ok(Data::text(v.package))),
        "role" => Term::new(Text, |v, _| Ok(Data::text(v.role))),
        "variant" => Term::new(Text, |v, _| Ok(Data::text(v.variant))),
        "template" => Term::new(Text, |v, _| Ok(Data::text(v.template))),
        "id" => Term::new(Text, |v, _| Ok(Data::text(v.id))),
        _ => return Err(format!("unknown template variable `{var}`")),
    })
}

pub(super) fn property(base: Term, key: &str) -> Result<Term> {
    use Type::*;
    Ok(match (base.ty, key) {
        (Record(def), key) => {
            let &(name, ty) = def
                .fields
                .iter()
                .find(|&&(name, _)| name == key)
                .ok_or_else(|| format!("no field `{key}` on {}", def.name))?;
            base.map(ty, move |data| {
                let Data::Record(record) = data else {
                    unreachable!("checked record")
                };
                record.field(name)
            })
        }
        (Service | Operation | Model | Trait, "id") => base.map(Text, |d| Data::text(d.id())),
        (Service | Operation | Model | Trait, "namespace") => {
            base.map(Text, |d| Data::text(namespace(d.id())))
        }
        (Service | Operation | Model | Trait, "name") => {
            base.map(Text, |d| Data::text(name(d.id())))
        }
        (Service | Operation | Model | Field, "traits") => {
            base.project(List(&Trait), |v, d| entries(&d.node(v)["traits"]))
        }
        (Service | Operation | Model | Field, "documentation") => {
            base.project(Optional(&Text), |v, d| {
                Data::optional(
                    d.node(v)["traits"]["smithy.api#documentation"]
                        .as_str()
                        .map(Data::text),
                )
            })
        }
        (Service, "version") => base.project(Optional(&Text), |v, d| {
            Data::optional(d.node(v)["version"].as_str().map(Data::text))
        }),
        (Service, "operations") => base.project(List(&Operation), |v, _| {
            Data::list(v.operations.iter().map(|s| Data::Shape(s)))
        }),
        (Service, "models") => base.project(List(&Model), |v, _| {
            Data::list(v.models.iter().map(|s| Data::Shape(s)))
        }),
        (Operation, "input") => {
            base.project(Optional(&Model), |v, d| model_ref(&d.node(v)["input"]))
        }
        (Operation, "output") => {
            base.project(Optional(&Model), |v, d| model_ref(&d.node(v)["output"]))
        }
        (Service | Operation, "errors") => base.project(List(&Model), |v, d| {
            Data::list(
                d.node(v)["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r["target"].as_str().map(Data::Shape)),
            )
        }),
        (Service | Operation | Model, "tags") => base.project(List(&Text), |v, d| {
            Data::list(
                d.node(v)["traits"]["smithy.api#tags"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s.as_str().map(Data::text)),
            )
        }),
        (Model, "fields") => base.project(List(&Field), |v, d| self::Field::all(d.node(v))),
        (Model, "kind") => base.project(Text, |v, d| {
            Data::text(d.node(v)["type"].as_str().unwrap_or_default())
        }),
        (Model, "ty") => base.project(Text, |v, d| {
            Data::text(v.strategy.render_type(v.model, d.id(), false))
        }),
        (Field, "name") => base.project(Text, |v, d| {
            Data::text(if d.field().kind == "structure" {
                v.strategy.member(d.id())
            } else {
                v.strategy.base_class(d.id())
            })
        }),
        (Field, "smithy_name") => base.map(Text, |d| Data::text(d.id())),
        (Field, "wire") => base.map(Text, |d| d.field().wire()),
        (Field, "target") => base.map(Text, |d| Data::text(d.field().target())),
        (Field, "optional") => base.map(Bool, |d| Data::Bool(d.field().optional())),
        (Field, "ty") => base.project(Text, |v, d| Data::text(d.field().ty(v))),
        (Trait, "value") => base.project(Node, |v, d| Data::Node(d.node(v))),
        (Node, "json") => base.project(Text, |v, d| Data::text(d.node(v).to_string())),
        (Loop, "index") => base.map(Int, |d| Data::Int(d.position().0 as u64 + 1)),
        (Loop, "index0") => base.map(Int, |d| Data::Int(d.position().0 as u64)),
        (Loop, "first") => base.map(Bool, |d| Data::Bool(d.position().0 == 0)),
        (Loop, "last") => base.map(Bool, |d| Data::Bool(d.position().0 + 1 == d.position().1)),
        _ => return sql::property(base, key),
    })
}
