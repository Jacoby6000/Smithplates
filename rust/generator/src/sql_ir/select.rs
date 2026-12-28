use super::*;
use std::collections::BTreeSet;

impl Select {
    pub(crate) fn column<'a>(
        &'a self,
        schema: &'a Schema,
        c: &QualifiedColumn,
    ) -> Result<(&'a str, &'a Column), String> {
        std::iter::once(&self.from)
            .chain(self.joins.iter().map(|j| &j.table))
            .find(|t| t.alias == c.alias)
            .and_then(|t| {
                schema.tables[&t.id]
                    .columns
                    .iter()
                    .find(|x| x.name == c.column)
                    .map(|col| (t.id.as_str(), col))
            })
            .ok_or_else(|| format!("unknown column {}.{}", c.alias, c.column))
    }
}

pub(super) fn extract(
    model: &Value,
    schema: &Schema,
    op: &Value,
    spec: &Value,
) -> Result<Select, String> {
    let input_id = io(op, "input");
    let input = &model["shapes"][input_id];
    if matches!(input_id, UNIT | DERIVED) || input["type"] != "structure" {
        return Err(format!(
            "input must be a structure with bind-parameter members; got '{input_id}'"
        ));
    }
    let output = io(op, "output");
    if output != DERIVED {
        return Err(format!("output must be {DERIVED}; got '{output}'"));
    }
    let table = schema.table(text(&spec["from"], "table")?)?;
    let (from, joins) = joins::resolve(
        schema,
        table,
        optional_text(&spec["from"], "alias")?,
        spec,
        false,
    )?;
    let scope = Scope {
        tables: std::iter::once(&from)
            .chain(joins.iter().map(|j| &j.table))
            .map(|r| (r, &schema.tables[&r.id]))
            .collect(),
        input,
    };
    let projections = scope.projections(spec)?;
    let mut aliases = BTreeSet::new();
    for projection in &projections {
        if !aliases.insert(projection.alias.as_str()) {
            return Err(format!("duplicate result alias '{}'", projection.alias));
        }
    }
    let predicates = scope.conditions(spec, "where", &BTreeSet::new())?;
    let mut group_by = Vec::new();
    for entry in entries(spec, "groupBy")? {
        let reference = entry
            .as_str()
            .ok_or("expected a column reference for groupBy")?;
        let column = scope
            .column(reference.trim())
            .map_err(|error| format!("groupBy references invalid column '{reference}': {error}"))?;
        group_by.push(column);
    }
    if !group_by.is_empty() {
        for projection in &projections {
            if let Expression::Column(column) = &projection.expression
                && !group_by.contains(column)
            {
                return Err(format!(
                    "groupBy is missing projection '{}'",
                    projection.alias
                ));
            }
        }
    }
    let having = scope.conditions(spec, "having", &aliases)?;
    let order_by = entries(spec, "orderBy")?
        .iter()
        .map(|entry| {
            let projection = text(entry, "projection")?;
            let direction = optional_text(entry, "direction")?.unwrap_or("asc");
            let direction = match direction.to_ascii_lowercase().as_str() {
                "asc" => Direction::Asc,
                "desc" => Direction::Desc,
                _ => {
                    return Err(format!(
                        "orderBy projection '{projection}' has unsupported direction '{direction}'"
                    ));
                }
            };
            if !aliases.contains(projection) {
                return Err(format!(
                    "orderBy references unknown projection '{projection}'"
                ));
            }
            Ok(OrderBy {
                projection: projection.to_owned(),
                direction,
            })
        })
        .collect::<Result<_, String>>()?;
    let limit_input = scope.pagination(spec, "limitInputMember")?;
    let offset_input = scope.pagination(spec, "offsetInputMember")?;
    Ok(Select {
        from,
        joins,
        projections,
        predicates,
        group_by,
        having,
        order_by,
        limit_input,
        offset_input,
    })
}

struct Scope<'a> {
    tables: Vec<(&'a TableRef, &'a Table)>,
    input: &'a Value,
}

impl Scope<'_> {
    fn column(&self, reference: &str) -> Result<QualifiedColumn, String> {
        if reference.is_empty() {
            return Err("reference must not be empty".into());
        }
        if reference.starts_with("input.") {
            return Err(format!(
                "reference '{reference}' is an input member, not a table column"
            ));
        }
        let (alias, name) = match reference.split_once('.') {
            Some((_, "")) => {
                return Err(format!("reference '{reference}' is missing a column name"));
            }
            Some((alias, name)) => (Some(alias), name),
            None => (None, reference),
        };
        let mut found = None;
        for &(table_ref, table) in &self.tables {
            if alias.is_some_and(|a| a != table_ref.alias) {
                continue;
            }
            let column = table
                .member(name)
                .or_else(|| table.columns.iter().find(|column| column.name == name));
            if let Some(column) = column {
                if found.is_some() {
                    return Err(format!(
                        "reference '{reference}' is ambiguous across tables; qualify it as alias.{name}"
                    ));
                }
                found = Some(table_ref.qualify(&column.name));
            } else if let Some(alias) = alias {
                return Err(format!(
                    "reference '{reference}' does not match any column on table alias '{alias}'"
                ));
            }
        }
        found.ok_or_else(|| match alias {
            Some(alias) => format!("unknown table alias '{alias}' in reference '{reference}'"),
            None => {
                format!("reference '{reference}' does not match any table column on from/joins")
            }
        })
    }

    fn projections(&self, spec: &Value) -> Result<Vec<Projection>, String> {
        let mut projections = Vec::new();
        if spec.get("projections").is_none() || spec["projections"] == "*" {
            let mut conflicts = Vec::new();
            for key in ["groupBy", "having", "orderBy"] {
                if !entries(spec, key)?.is_empty() {
                    conflicts.push(key);
                }
            }
            if !conflicts.is_empty() {
                return Err(format!(
                    "projections \"*\" selects all table columns and cannot be used with {}; provide an explicit projection list",
                    conflicts.join(", ")
                ));
            }
            for &(table_ref, table) in &self.tables {
                for column in &table.columns {
                    projections.push(Projection {
                        alias: format!("{}_{}", table_ref.alias, column.member),
                        expression: Expression::Column(table_ref.qualify(&column.name)),
                    });
                }
            }
        } else {
            for item in entries(spec, "projections")? {
                let alias = text(item, "alias")?.to_owned();
                let source = text(item, "source")?.trim();
                let expression = if let Some(aggregate) = optional_text(item, "aggregate")? {
                    let function = match aggregate.to_ascii_lowercase().as_str() {
                        "sum" => Aggregate::Sum,
                        "count" => Aggregate::Count,
                        "max" => Aggregate::Max,
                        "min" => Aggregate::Min,
                        "avg" => Aggregate::Avg,
                        _ => {
                            return Err(format!(
                                "projection '{alias}' has unsupported aggregate function '{aggregate}'"
                            ));
                        }
                    };
                    if source == "*" && function == Aggregate::Count {
                        Expression::CountAll
                    } else {
                        Expression::Aggregate(function, self.column(source)?)
                    }
                } else {
                    Expression::Column(self.column(source)?)
                };
                projections.push(Projection { alias, expression });
            }
        }
        if projections.is_empty() {
            return Err("projections must contain at least one entry".into());
        }
        Ok(projections)
    }

    fn conditions(
        &self,
        spec: &Value,
        clause: &str,
        aliases: &BTreeSet<&str>,
    ) -> Result<Vec<Predicate>, String> {
        entries(spec, clause)?
            .iter()
            .map(|entry| {
                let operator = optional_text(entry, "operator")?.unwrap_or("=");
                if !matches!(operator, "=" | "eq") {
                    return Err(format!(
                        "{clause} condition has unsupported operator '{operator}'"
                    ));
                }
                let operand = |key| {
                    self.operand(text(entry, key)?.trim(), aliases)
                        .map_err(|e| format!("{clause} {key}: {e}"))
                };
                Ok(Predicate::Equal(operand("left")?, operand("right")?))
            })
            .collect()
    }

    fn operand(&self, reference: &str, aliases: &BTreeSet<&str>) -> Result<Operand, String> {
        if let Some(member) = reference.strip_prefix("input.") {
            if member.is_empty() || member.contains('.') {
                return Err(format!(
                    "reference '{reference}' must be 'input.<memberName>'"
                ));
            }
            if self.input["members"].get(member).is_none() {
                return Err(format!(
                    "input member '{member}' is not declared on the operation input structure"
                ));
            }
            Ok(Operand::Input(member.to_owned()))
        } else if aliases.contains(reference) {
            Ok(Operand::Projection(reference.to_owned()))
        } else {
            self.column(reference).map(Operand::Column)
        }
    }

    fn pagination(&self, spec: &Value, key: &str) -> Result<Option<String>, String> {
        let name = optional_text(spec, key)?;
        if let Some(name) = name
            && self.input["members"].get(name).is_none()
        {
            return Err(format!(
                "{key} '{name}' is not a member of the operation input structure"
            ));
        }
        Ok(name.map(str::to_owned))
    }
}
