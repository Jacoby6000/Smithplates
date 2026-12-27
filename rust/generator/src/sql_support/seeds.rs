//! Seed required foreign keys before exercising the generated service.

use super::{
    TABLE,
    samples::{Field, enum_member, fields, suffix},
    uuid,
};
use crate::View;
use std::collections::BTreeMap;

struct Seed<'a> {
    table: &'a str,
    values: BTreeMap<&'a str, &'a str>,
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
    table: &'a str,
    incoming: Option<(&'a str, &'a str)>,
    path: &mut Vec<&'a str>,
    seeds: &mut Vec<Seed<'a>>,
) -> Result<(), String> {
    path.push(table);
    for field in fields(v.shape(table)).into_iter().filter(|f| !f.optional()) {
        let Some((target, key)) = reference(v, field)? else {
            continue;
        };
        if path.contains(&target) {
            continue;
        }
        let input = incoming
            .filter(|(column, _)| *column == field.column())
            .map_or(field.column(), |(_, seed)| seed);
        collect(v, target, Some((key.column(), input)), path, seeds)?;
        // Different references to one target key need separate parent rows.
        if let Some(seed) = seeds.iter_mut().find(|s| {
            s.table == target
                && s.values
                    .get(key.column())
                    .is_none_or(|&existing| existing == input)
        }) {
            seed.values.insert(key.column(), input);
        } else {
            seeds.push(Seed {
                table: target,
                values: BTreeMap::from([(key.column(), input)]),
            });
        }
    }
    path.pop();
    Ok(())
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn literal(v: &View<'_>, field: Field<'_>, seed: &str, updated: bool) -> Result<String, String> {
    let source = reference(v, field)?.map_or(field, |(_, key)| key);
    let shape = v.shape(source.target());
    let traits = &source.member["traits"];
    let suffix = suffix(seed, updated);
    let value = match shape["type"].as_str().unwrap_or_default() {
        _ if !traits["smithplates.codegen.sql#sqlJson"].is_null() => "'{}'".into(),
        "string" if crate::ddl::uuid_member(&v.model["shapes"], field.member) => {
            quote(&uuid::sample(&suffix))
        }
        "string" => quote(&format!("integration-{suffix}")),
        "enum" => {
            let (name, value) = enum_member(shape)?;
            quote(value.as_str().unwrap_or(name))
        }
        "intEnum" => enum_member(shape)?.1.to_string(),
        "integer" | "long" => "42".into(),
        "boolean" => "true".into(),
        "blob" => "X'00'".into(),
        "document" => "'{}'".into(),
        "timestamp" => {
            let format = traits["smithy.api#timestampFormat"]
                .as_str()
                .or_else(|| shape["traits"]["smithy.api#timestampFormat"].as_str());
            if format == Some("epoch-seconds") {
                "1704067200"
            } else {
                "'2024-01-01T00:00:00Z'"
            }
            .into()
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

pub(super) fn statements(v: &View<'_>, table: &str) -> Result<Vec<String>, String> {
    let mut seeds = Vec::new();
    collect(v, table, None, &mut Vec::new(), &mut seeds)?;
    let mut statements = Vec::new();
    for updated in [false, true] {
        for seed in &seeds {
            let shape = v.shape(seed.table);
            let table = shape["traits"][TABLE]["name"]
                .as_str()
                .ok_or_else(|| format!("missing SQL table name: {}", seed.table))?
                .trim();
            let mut names = Vec::new();
            let mut values = Vec::new();
            for field in fields(shape) {
                if field.primary() || (!field.optional() && !field.managed()) {
                    let key = field.column();
                    let input = seed.values.get(key).copied().unwrap_or(key);
                    names.push(key);
                    values.push(literal(v, field, input, updated)?);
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
