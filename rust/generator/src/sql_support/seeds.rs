//! Seed required foreign keys before exercising the generated service.

use super::{
    TABLE,
    samples::{Field, enum_member, fields, suffix},
    uuid,
};
use crate::{View, sql_models::SqlView};
use std::collections::BTreeMap;

struct Seed<'a> {
    table: &'a str,
    values: BTreeMap<&'a str, Input<'a>>,
    row: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Input<'a> {
    name: &'a str,
    unique_row: Option<usize>,
}

impl<'a> Seed<'a> {
    fn input(&self, field: Field<'a>) -> Input<'a> {
        let name = field.column();
        self.values.get(name).copied().unwrap_or(Input {
            name,
            unique_row: (field.unique() && !self.values.is_empty()).then_some(self.row),
        })
    }
}

fn reference<'a>(
    v: &'a View<'_>,
    field: Field<'a>,
) -> Result<Option<(&'a str, Field<'a>)>, String> {
    let fk = &field.member["traits"]["smithplates.codegen.sql#sqlForeignKey"];
    let Some(table) = fk["references"].as_str() else {
        return Ok(None);
    };
    let column = fk["column"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let target = fields(v.shape(table))
        .into_iter()
        .find(|f| match column {
            Some(key) => key == f.column(),
            None => f.primary(),
        })
        .ok_or_else(|| format!("missing referenced column on {table} for {}", field.name))?;
    Ok(Some((table, target)))
}

fn collect<'a>(
    v: &'a View<'_>,
    seed: &mut Seed<'a>,
    path: &mut Vec<&'a str>,
    seeds: &mut Vec<Seed<'a>>,
    by_table: &mut BTreeMap<&'a str, Vec<usize>>,
) -> Result<(), String> {
    path.push(seed.table);
    for field in fields(v.shape(seed.table)) {
        let pinned = seed.values.contains_key(field.column());
        if field.optional() && !pinned {
            continue;
        }
        let Some((target, key)) = reference(v, field)? else {
            continue;
        };
        if path.contains(&target) {
            continue;
        }
        // Uniqueness is per column. Independent FKs can share a parent key
        // at the same row position. Preserve root samples and forwarded keys.
        let input = seed.input(field);
        let reusable = !pinned && input.unique_row.is_some();
        let rows = by_table.entry(target).or_default();
        if let Some(index) = rows.iter().copied().find(|&i| {
            seeds[i].values.get(key.column()).map_or(
                key.member["traits"]["smithplates.codegen.sql#sqlForeignKey"].is_null(),
                |&existing| {
                    existing == input || (reusable && existing.unique_row == input.unique_row)
                },
            )
        }) {
            let parent = &mut seeds[index];
            let value = *parent.values.entry(key.column()).or_insert(input);
            if value != input {
                seed.values.insert(field.column(), value);
            }
        } else {
            let mut parent = Seed {
                table: target,
                values: BTreeMap::from([(key.column(), input)]),
                row: rows.len(),
            };
            collect(v, &mut parent, path, seeds, by_table)?;
            by_table.entry(target).or_default().push(seeds.len());
            seeds.push(parent);
        }
    }
    path.pop();
    Ok(())
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn literal(
    v: &SqlView<'_>,
    field: Field<'_>,
    input: Input<'_>,
    updated: bool,
) -> Result<String, String> {
    let source = reference(v, field)?.map_or(field, |(_, key)| key);
    let shape = v.shape(source.target());
    let traits = &source.member["traits"];
    let mut suffix = suffix(input.name, updated);
    if let Some(row) = input.unique_row.filter(|&row| row > 0) {
        suffix.push_str(&format!("-{row}"));
    }
    // A forwarded key can cross tables with different numbers of seed rows.
    let index = input
        .unique_row
        .map_or(0, |row| 2 * row + usize::from(updated));
    let value = match shape["type"].as_str().unwrap_or_default() {
        _ if !traits["smithplates.codegen.sql#sqlJson"].is_null()
            || shape["type"] == "document" =>
        {
            if index == 0 {
                "'{}'".into()
            } else {
                format!("'{{\"seed\":{index}}}'")
            }
        }
        "string" if v.uuid_member(field.member) => quote(&uuid::sample(&suffix)),
        "string" => quote(&format!("integration-{suffix}")),
        "enum" => {
            let (name, value) = enum_member(shape, index)?;
            quote(value.as_str().unwrap_or(name))
        }
        "intEnum" => enum_member(shape, index)?.1.to_string(),
        "integer" | "long" => (42 + index).to_string(),
        "boolean" => (index == 0).to_string(),
        "blob" if input.unique_row.is_some() => quote(&format!("seed-{index}")),
        "blob" => "X'00'".into(),
        "timestamp" => {
            let format = traits["smithy.api#timestampFormat"]
                .as_str()
                .or_else(|| shape["traits"]["smithy.api#timestampFormat"].as_str());
            if format == Some("epoch-seconds") {
                (1_704_067_200 + index).to_string()
            } else if index == 0 {
                "'2024-01-01T00:00:00Z'".into()
            } else {
                format!("'2024-01-01T00:00:00.{index:06}Z'")
            }
        }
        _ => {
            return Err(format!(
                "unsupported SQL seed column type: {}",
                source.target()
            ));
        }
    };
    Ok(value)
}

pub(super) fn statements(
    v: &SqlView<'_>,
    table: &str,
    caller_key: Option<Field<'_>>,
) -> Result<Vec<String>, String> {
    let table_name = |id: &str| {
        v.shape(id)["traits"][TABLE]["name"]
            .as_str()
            .map(str::trim)
            .ok_or_else(|| format!("missing SQL table name: {id}"))
    };
    let mut seeds = Vec::new();
    let mut root = Seed {
        table,
        values: BTreeMap::new(),
        row: 0,
    };
    collect(
        v,
        &mut root,
        &mut Vec::new(),
        &mut seeds,
        &mut BTreeMap::new(),
    )?;
    let mut statements = Vec::new();
    // PostgreSQL scenarios share a disposable database. Reset only the
    // deterministic caller key or unique UUID; its parent rows can be reused.
    if v.variant == "postgres"
        && let Some(key) = caller_key
    {
        let name = table_name(table)?;
        let value = literal(v, key, root.input(key), false)?;
        statements.push(format!(
            "DELETE FROM {name} WHERE {} = {value};",
            key.column()
        ));
    }
    for updated in [false, true] {
        for seed in &seeds {
            let shape = v.shape(seed.table);
            let table = table_name(seed.table)?;
            let mut names = Vec::new();
            let mut values = Vec::new();
            for field in fields(shape) {
                if seed.values.contains_key(field.column())
                    || field.primary()
                    || (!field.optional() && !field.managed())
                {
                    let key = field.column();
                    names.push(key);
                    values.push(literal(v, field, seed.input(field), updated)?);
                }
            }
            if !names.is_empty() {
                let statement = format!(
                    "INSERT INTO {table} ({}) VALUES ({}) ON CONFLICT DO NOTHING;",
                    names.join(", "),
                    values.join(", ")
                );
                if !statements.contains(&statement) {
                    statements.push(statement);
                }
            }
        }
    }
    Ok(statements)
}
