//! Dialect-independent SQL service and query extraction from a normalized Smithy model.
//! Schema maps use absolute shape IDs. Write bindings use Smithy member names;
//! resolved select expressions use physical column names and effective table aliases.

use crate::model::Service;
use crate::neutral::NeutralType;
use serde_json::Value;
use std::collections::BTreeMap;

mod catalog;
mod joins;
mod queries;
mod select;
#[cfg(test)]
mod tests;

const UNIT: &str = "smithy.api#Unit";
const DERIVED: &str = "smithplates.codegen.sql#DerivedStruct";
const BOOLEAN: &str = "smithy.api#Boolean";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Schema {
    pub tables: BTreeMap<String, Table>,
    pub services: BTreeMap<String, SqlService>,
    /// Keyed by operation ID, or by the input structure ID for `@sqlUpdate`.
    pub queries: BTreeMap<String, Query>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SqlService {
    pub version: String,
    pub operations: Vec<Operation>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Operation {
    pub id: String,
    pub input: String,
    pub output: String,
    pub errors: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Table {
    pub id: String,
    pub name: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Column {
    pub member: String,
    pub name: String,
    pub target: String,
    pub ty: NeutralType,
    pub primary: bool,
    pub required: bool,
    pub generation: Option<Generation>,
    pub foreign_key: Option<ForeignKey>,
    pub json: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub table: String,
    pub column: String,
    pub unique: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Generation {
    AutoUuid,
    AutoIncrement,
    CreatedTimestamp,
    UpdatedTimestamp,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Query {
    Insert {
        table: String,
        columns: Vec<String>,
        returning: Vec<String>,
    },
    Update {
        table: String,
        set: Vec<String>,
        keys: Vec<String>,
        returning: Vec<String>,
        boolean_member: Option<String>,
    },
    Delete {
        table: String,
        /// Primary keys are both the WHERE bindings and the RETURNING columns.
        keys: Vec<String>,
        boolean_member: Option<String>,
    },
    SelectOne {
        /// Project every primary column, followed by each joined table in order.
        from: TableRef,
        keys: Vec<String>,
        joins: Vec<Join>,
    },
    Select(Select),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Select {
    pub from: TableRef,
    pub joins: Vec<Join>,
    pub projections: Vec<Projection>,
    pub predicates: Vec<Predicate>,
    pub group_by: Vec<QualifiedColumn>,
    pub having: Vec<Predicate>,
    pub order_by: Vec<OrderBy>,
    pub limit_input: Option<String>,
    pub offset_input: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TableRef {
    pub id: String,
    /// The explicit alias, or the physical table name when no alias was supplied.
    pub alias: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Join {
    pub table: TableRef,
    pub kind: JoinKind,
    pub on: Option<(QualifiedColumn, QualifiedColumn)>,
    /// Select-one queries project all joined columns into nested results.
    pub nested: Option<Cardinality>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Cardinality {
    One,
    Optional,
    Many,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
    Cross,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct QualifiedColumn {
    pub alias: String,
    pub column: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Projection {
    pub alias: String,
    pub expression: Expression,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Expression {
    Column(QualifiedColumn),
    Aggregate(Aggregate, QualifiedColumn),
    CountAll,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Aggregate {
    Sum,
    Count,
    Max,
    Min,
    Avg,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Predicate {
    Equal(Operand, Operand),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Operand {
    Input(String),
    Column(QualifiedColumn),
    Projection(String),
}

impl Query {
    pub(crate) fn derived_table(&self) -> Option<&str> {
        match self {
            Self::Insert { table, .. }
            | Self::Update { table, .. }
            | Self::Delete { table, .. } => Some(table),
            Self::SelectOne { from, .. } => Some(&from.id),
            Self::Select(_) => None,
        }
    }

    /// Smithy member names in SQL parameter order, including repeated uses.
    pub fn bound_members(&self) -> impl Iterator<Item = &str> {
        let (values, keys, select): (&[String], &[String], Option<&Select>) = match self {
            Self::Insert { columns, .. } => (columns, &[], None),
            Self::Update { set, keys, .. } => (set, keys, None),
            Self::Delete { keys, .. } | Self::SelectOne { keys, .. } => (&[], keys, None),
            Self::Select(select) => (&[], &[], Some(select)),
        };
        let inputs = select.into_iter().flat_map(|s| {
            s.predicates
                .iter()
                .chain(&s.having)
                .flat_map(|Predicate::Equal(left, right)| [left, right])
                .filter_map(|operand| match operand {
                    Operand::Input(name) => Some(name),
                    _ => None,
                })
                .chain(&s.limit_input)
                .chain(&s.offset_input)
        });
        values.iter().chain(keys).chain(inputs).map(String::as_str)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct OrderBy {
    pub projection: String,
    pub direction: Direction,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, m)| (k.as_str(), m))
}

fn sql<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node["traits"].get(format!("smithplates.codegen.sql#{key}"))
}

fn io<'a>(op: &'a Value, slot: &str) -> &'a str {
    op[slot]["target"].as_str().unwrap_or(UNIT)
}

fn text<'a>(node: &'a Value, key: &str) -> Result<&'a str, String> {
    node[key]
        .as_str()
        .ok_or_else(|| format!("expected a string for {key}"))
}

fn optional_text<'a>(node: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    node.get(key).map(|_| text(node, key)).transpose()
}

fn entries<'a>(node: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match node.get(key) {
        None => Ok(&[]),
        Some(Value::Array(entries)) => Ok(entries),
        Some(_) => Err(format!("expected a list for {key}")),
    }
}

/// Validate all annotated queries, including operations outside the emitted services.
/// Call before filtering services or selecting a dialect.
pub fn extract(model: &Value, services: &[Service]) -> Result<Schema, String> {
    extract_with_ddl(model, services).map(|(schema, _)| schema)
}

pub(crate) fn extract_with_ddl<'a>(
    model: &'a Value,
    services: &[Service],
) -> Result<(Schema, crate::ddl::Schema<'a>), String> {
    let ddl = crate::ddl::Schema::extract(model)?;
    let mut schema = Schema {
        tables: catalog::tables(model)?,
        ..Schema::default()
    };
    let mut errors = Vec::new();
    for service in services {
        match catalog::service(model, service) {
            Ok(value) => {
                schema.services.insert(service.id.clone(), value);
            }
            Err(error) => errors.push(error),
        }
    }
    for (id, shape) in model["shapes"].as_object().ok_or("missing shapes")? {
        match queries::extract(model, &schema, id, shape) {
            Ok(Some(query)) => {
                schema.queries.insert(id.clone(), query);
            }
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok((schema, ddl))
    } else {
        Err(errors.join("; "))
    }
}
