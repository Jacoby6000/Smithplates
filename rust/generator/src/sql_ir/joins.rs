use super::*;
use std::collections::BTreeSet;

impl TableRef {
    fn new(table: &Table, alias: Option<&str>) -> Self {
        Self {
            id: table.id.clone(),
            alias: alias.unwrap_or(&table.name).to_owned(),
        }
    }

    pub(super) fn qualify(&self, column: &str) -> QualifiedColumn {
        QualifiedColumn {
            alias: self.alias.clone(),
            column: column.to_owned(),
        }
    }
}

pub(super) fn resolve(
    schema: &Schema,
    primary: &Table,
    alias: Option<&str>,
    spec: &Value,
    select_one: bool,
) -> Result<(TableRef, Vec<Join>), String> {
    let from = TableRef::new(primary, alias);
    let mut aliases = BTreeSet::from([from.alias.clone()]);
    let mut joins = Vec::new();
    for entry in entries(spec, "joins")? {
        let id = text(entry, "table")?;
        if id == primary.id {
            return Err(format!("join table '{id}' duplicates primary table '{id}'"));
        }
        let table = TableRef::new(schema.table(id)?, optional_text(entry, "tableAlias")?);
        if !aliases.insert(table.alias.clone()) {
            return Err(format!("duplicate table alias '{}'", table.alias));
        }
        let kind = optional_text(entry, "type")?.unwrap_or("inner");
        let mut kind = match kind.to_ascii_lowercase().as_str() {
            "inner" => JoinKind::Inner,
            "left" => JoinKind::Left,
            "right" => JoinKind::Right,
            "full" => JoinKind::Full,
            "cross" => JoinKind::Cross,
            _ => return Err(format!("unsupported join type '{kind}'")),
        };
        let mut on = None;
        let mut nested = None;
        if kind != JoinKind::Cross || select_one {
            let (columns, cardinality) = relationship(schema, &from, &joins, &table, kind)?;
            if kind != JoinKind::Cross {
                on = Some(columns);
            }
            if select_one {
                nested = Some(cardinality);
                if kind == JoinKind::Inner && cardinality == Cardinality::Many {
                    kind = JoinKind::Left;
                }
            }
        }
        joins.push(Join {
            table,
            kind,
            on,
            nested,
        });
    }
    Ok((from, joins))
}

fn edges<'a>(
    source: &'a Table,
    target: &'a Table,
) -> impl Iterator<Item = (&'a Column, &'a ForeignKey)> {
    source.columns.iter().filter_map(move |column| {
        let fk = column.foreign_key.as_ref()?;
        (fk.table == target.id).then_some((column, fk))
    })
}

fn relationship(
    schema: &Schema,
    from: &TableRef,
    joins: &[Join],
    right: &TableRef,
    kind: JoinKind,
) -> Result<((QualifiedColumn, QualifiedColumn), Cardinality), String> {
    let target = schema.table(&right.id)?;
    // Resolve transitive joins from the nearest previous related table.
    let previous = joins.iter().rev().map(|join| {
        // An absent parent nulls even a required FK on a subsequent outer join.
        let nullable = matches!(join.kind, JoinKind::Left | JoinKind::Full)
            && matches!(join.nested, Some(Cardinality::Optional | Cardinality::Many));
        (&join.table, nullable)
    });
    for (left, nullable) in previous.chain([(from, false)]) {
        let source = schema.table(&left.id)?;
        let forward = edges(source, target).map(|(column, fk)| {
            let cardinality = if !column.required
                || nullable && matches!(kind, JoinKind::Left | JoinKind::Full)
            {
                Cardinality::Optional
            } else {
                Cardinality::One
            };
            (
                (left.qualify(&column.name), right.qualify(&fk.column)),
                cardinality,
            )
        });
        let reverse = edges(target, source).map(|(column, fk)| {
            (
                (left.qualify(&fk.column), right.qualify(&column.name)),
                Cardinality::Many,
            )
        });
        let mut matches = forward.chain(reverse);
        let Some(edge) = matches.next() else { continue };
        if matches.next().is_some() {
            return Err(format!(
                "cannot join '{}' to '{}': multiple @sqlForeignKey relationships",
                target.name, source.name
            ));
        }
        return Ok(edge);
    }
    Err(format!(
        "cannot join '{}' to '{}': no @sqlForeignKey relationship",
        target.name,
        schema.table(&from.id)?.name
    ))
}
