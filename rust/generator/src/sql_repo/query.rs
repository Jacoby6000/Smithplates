use super::types::{Column, Table, has, members, target};
use crate::{
    name,
    sql_ir::{Cardinality, Join, JoinKind, Schema},
    sql_models::SqlView,
};
use std::collections::{HashMap, hash_map::Entry};
use std::fmt::Write;

const DERIVED: &str = "smithplates.codegen.sql#DerivedStruct";

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub(super) enum Kind {
    Insert,
    Select,
    Update,
    Delete,
}

pub(super) struct Nested {
    pub member: String,
    pub shape: String,
    pub collection: bool,
    pub optional: bool,
    pub offset: usize,
    pub fields: Vec<Column>,
}

impl Nested {
    pub fn key_index(&self) -> usize {
        self.offset + self.fields.iter().position(|c| c.primary).unwrap_or(0)
    }
}

pub(super) struct Query {
    pub operation: String,
    pub kind: Kind,
    pub params: Vec<Column>,
    pub statement: String,
    pub output: String,
    pub response: String,
    pub errors: Vec<String>,
    pub fields: Vec<Column>,
    pub nested: Vec<Nested>,
    pub scalar: bool,
    pub bool_member: Option<String>,
    pub rowcount: bool,
    pub dict: bool,
}

crate::expose!(Query {
    params, response, statement, rowcount, operation
} computed { class_row: Bool, aggregate: Bool });

impl Query {
    pub fn class_row(&self) -> bool {
        self.kind == Kind::Select && self.nested.is_empty() && !self.dict
    }

    pub fn aggregate(&self) -> bool {
        self.nested.iter().any(|join| join.collection)
    }

    pub fn results(&self) -> impl Iterator<Item = &Column> {
        self.fields
            .iter()
            .chain(self.nested.iter().flat_map(|join| &join.fields))
    }
}

pub(super) fn plan(v: &SqlView<'_>, postgres: bool, sql: &Schema) -> Result<Vec<Query>, String> {
    let mut queries = Vec::new();
    let mut tables = HashMap::new();
    for id in v.operations {
        let operation = v.shape(id);
        if has(operation, "smithplates.codegen.sql#sqlDeriveSelect") {
            return Err(format!(
                "@sqlDeriveSelect on {id} is unsupported for Python SQL implementations"
            ));
        }
        let Some((kind, key)) = [
            (Kind::Insert, "smithplates.codegen.sql#sqlDeriveInsert"),
            (Kind::Select, "smithplates.codegen.sql#sqlDeriveSelectOne"),
            (Kind::Update, "smithplates.codegen.sql#sqlDeriveUpdate"),
            (Kind::Delete, "smithplates.codegen.sql#sqlDeriveDelete"),
        ]
        .into_iter()
        .find(|(_, key)| has(operation, key)) else {
            continue;
        };
        if operation["input"]["target"] != DERIVED {
            return Err(format!("@{} on {id} requires input {DERIVED}", name(key)));
        }
        let spec = &operation["traits"][key];
        let table_id = spec["targetTable"]
            .as_str()
            .ok_or_else(|| format!("missing targetTable on {id}"))?;
        let table = match tables.entry(table_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(Table::load(v, table_id)?),
        };
        let output = target(&operation["output"]).map_err(|_| format!("missing output on {id}"))?;
        let query = derive(
            v,
            id,
            output,
            kind,
            sql.select_one_joins(id),
            table,
            postgres,
        )
        .map_err(|e| format!("{id}: {e}"))?;
        queries.push(query);
    }
    // Smithy serializers can canonicalize the service operation set by ID.
    // Preserve a supplied declaration order; use CRUD order for canonical sets.
    if !v.operations.is_sorted() {
        return Ok(queries);
    }
    let declared = v.shape(v.service)["operations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|op| op["target"].as_str())
        .map(name)
        .collect::<Vec<_>>();
    if declared.is_sorted() {
        queries.sort_by_key(|q| q.kind);
    } else {
        let mut positions = HashMap::new();
        for (index, name) in declared.into_iter().enumerate() {
            positions.entry(name).or_insert(index);
        }
        queries.sort_by_cached_key(|q| positions.get(q.operation.as_str()).copied());
    }
    Ok(queries)
}

fn names(cols: &[Column]) -> String {
    cols.iter()
        .map(|c| c.column.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn derive(
    v: &SqlView<'_>,
    id: &str,
    output: &str,
    kind: Kind,
    joins: &[Join],
    table: &Table,
    postgres: bool,
) -> Result<Query, String> {
    let placeholder = if postgres { "%s" } else { "?" };
    let output_shape = v.shape(output);
    let keys = table.keys().cloned().collect::<Vec<_>>();
    let table_name = &table.name;
    if keys.is_empty() && kind != Kind::Insert {
        return Err(format!(
            "table '{table_name}' has no @sqlPrimaryKey members for whereClause"
        ));
    }
    let mut q = Query {
        operation: name(id).into(),
        kind,
        output: name(output).into(),
        response: String::new(),
        errors: Vec::new(),
        params: Vec::new(),
        statement: String::new(),
        fields: Vec::new(),
        nested: Vec::new(),
        scalar: false,
        bool_member: None,
        rowcount: false,
        dict: false,
    };
    let mut returning = Vec::new();
    if matches!(kind, Kind::Update | Kind::Delete) {
        if output == "smithy.api#Boolean" {
            q.output = "bool".into();
        } else {
            let mut fields = members(output_shape);
            match (fields.next(), fields.next()) {
                (Some((key, m)), None)
                    if output_shape["type"] == "structure"
                        && m["target"] == "smithy.api#Boolean" =>
                {
                    q.bool_member = Some(key.into())
                }
                _ => {
                    return Err(
                        "output must be Boolean or a structure with exactly one Boolean member"
                            .into(),
                    );
                }
            }
        }
    }
    match kind {
        Kind::Insert => {
            q.params = table.columns.iter().filter(|c| !c.auto).cloned().collect();
            q.statement = if q.params.is_empty() {
                format!("INSERT INTO {table_name} DEFAULT VALUES")
            } else {
                let values = vec![placeholder; q.params.len()].join(", ");
                format!(
                    "INSERT INTO {table_name} ({}) VALUES ({values})",
                    names(&q.params)
                )
            };
            if output_shape["type"] == "structure" && output != "smithy.api#Unit" {
                q.dict = true;
                for (field, _) in members(output_shape) {
                    let c = table
                        .columns
                        .iter()
                        .find(|c| c.member == field)
                        .ok_or_else(|| {
                            format!("output member {field} is not on table '{table_name}'")
                        })?;
                    q.fields.push(c.clone());
                }
            } else {
                let key = members(v.shape(&table.id))
                    .find_map(|(field, _)| {
                        keys.iter()
                            .find(|c| c.member == field && c.target == output)
                    })
                    .ok_or_else(|| {
                        format!(
                            "output {output} does not match a primary key target on '{table_name}'"
                        )
                    })?;
                q.scalar = true;
                q.output = key.ty.python();
                q.fields.push(key.clone());
            }
            returning.clone_from(&q.fields);
        }
        Kind::Update => {
            q.params = table
                .columns
                .iter()
                .filter(|c| !c.primary && !c.created && !c.updated)
                .cloned()
                .collect();
            if q.params.is_empty() {
                return Err(format!(
                    "table '{table_name}' has no updatable columns for updateFields"
                ));
            }
            let mut assignments = q
                .params
                .iter()
                .map(|c| format!("{} = {placeholder}", c.column))
                .collect::<Vec<_>>();
            for column in table.columns.iter().filter(|c| c.updated) {
                let value = match (column.epoch, postgres) {
                    (false, _) => "CURRENT_TIMESTAMP",
                    (true, true) => "ROUND(EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::numeric, 3)",
                    (true, false) => "unixepoch('subsec')",
                };
                assignments.push(format!("{} = {value}", column.column));
                returning.push(column.clone());
            }
            q.rowcount = returning.is_empty();
            q.statement = format!("UPDATE {table_name}\nSET {}\n", assignments.join(", "));
        }
        Kind::Delete => {
            q.statement = format!("DELETE FROM {table_name} ");
            returning.clone_from(&keys);
        }
        Kind::Select => {
            let expected = if joins.is_empty() { &table.id } else { DERIVED };
            if output != expected {
                return Err(format!("@sqlDeriveSelectOne requires output {expected}"));
            }
            let mut projection = table
                .columns
                .iter()
                .map(|c| format!("{table_name}.{}", c.column))
                .collect::<Vec<_>>();
            let mut from = table_name.clone();
            if !joins.is_empty() {
                q.output = format!("{}Result", q.operation);
                write!(from, " AS {table_name}").unwrap();
                q.nested = join_tables(v, joins, &mut projection, &mut from)?;
            } else {
                // psycopg class_row passes column names directly to the constructor.
                // Renamed fields and numeric timestamps need explicit conversion.
                q.dict = table
                    .columns
                    .iter()
                    .any(|c| c.json || postgres && (c.column != c.member || c.epoch));
            }
            q.statement = format!("SELECT {}\nFROM {from}\n", projection.join(", "));
            q.fields.clone_from(&table.columns);
        }
    }
    if kind != Kind::Insert {
        let prefix = if q.nested.is_empty() {
            String::new()
        } else {
            format!("{table_name}.")
        };
        let where_clause = keys
            .iter()
            .map(|c| format!("{prefix}{} = {placeholder}", c.column))
            .collect::<Vec<_>>()
            .join(" AND ");
        write!(q.statement, "WHERE {where_clause}").unwrap();
        q.params.extend(keys);
    }
    if !returning.is_empty() {
        write!(q.statement, " RETURNING {}", names(&returning)).unwrap();
    }
    q.statement.push(';');
    q.response.clone_from(&q.output);
    if kind == Kind::Select {
        q.response.push_str(" | None");
    } else {
        for error in v.shape(id)["errors"].as_array().into_iter().flatten() {
            let class = name(target(error)?);
            write!(q.response, " | {class}").unwrap();
            q.errors.push(class.into());
        }
    }
    Ok(q)
}

fn join_tables(
    v: &SqlView<'_>,
    joins: &[Join],
    projection: &mut Vec<String>,
    from: &mut String,
) -> Result<Vec<Nested>, String> {
    let mut nested = Vec::new();
    for join in joins {
        let id = &join.table.id;
        let table = Table::load(v, id)?;
        let alias = &join.table.alias;
        let kind = match join.kind {
            JoinKind::Inner => "INNER",
            JoinKind::Left => "LEFT",
            JoinKind::Right => "RIGHT",
            JoinKind::Full => "FULL OUTER",
            JoinKind::Cross => "CROSS",
        };
        write!(from, "\n{kind} JOIN {}", table.name).unwrap();
        if alias != &table.name {
            write!(from, " AS {alias}").unwrap();
        }
        if let Some((left, right)) = &join.on {
            write!(
                from,
                " ON {}.{} = {}.{}",
                left.alias, left.column, right.alias, right.column
            )
            .unwrap();
        }
        let offset = projection.len();
        projection.extend(
            table
                .columns
                .iter()
                .map(|c| format!("{alias}.{0} AS {alias}_{0}", c.column)),
        );
        let (member, _) = crate::sql_models::joined_field(v, join)?;
        // The row guard handles a missing joined object. Within a present
        // object, required columns (including UUID keys) stay non-null.
        nested.push(Nested {
            member,
            shape: name(id).into(),
            collection: join.nested == Some(Cardinality::Many),
            optional: join.nested == Some(Cardinality::Optional),
            offset,
            fields: table.columns,
        });
    }
    Ok(nested)
}
