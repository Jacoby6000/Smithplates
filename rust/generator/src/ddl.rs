//! Schema validation and initial SQL migrations for the projected Smithy model.

mod render;
mod schema;
#[cfg(test)]
mod tests;

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Sqlite,
    Postgres,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DialectSettings {
    enable: Option<bool>,
    migration_location: Option<String>,
}

fn migration_path(sql: &Value, key: &str) -> Result<Option<String>, String> {
    let Some(settings) = sql.get(key).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    if !settings.is_object() {
        return Err(format!("smithplates language sql.{key} must be an object"));
    }
    let settings = DialectSettings::deserialize(settings)
        .map_err(|e| format!("smithplates language sql.{key}: {e}"))?;
    if settings.enable != Some(true) {
        return Ok(None);
    }
    let directory = settings.migration_location.ok_or_else(|| {
        format!("smithplates language sql.{key} requires `migrationLocation` when `enable` is true")
    })?;
    if directory.ends_with(".sql") {
        return Err(format!(
            "smithplates language sql.{key} `migrationLocation` must be a directory path for versioned migrations, not a .sql file: {directory}"
        ));
    }
    let directory = directory.strip_suffix('/').unwrap_or(&directory);
    let directory = directory.strip_suffix('\\').unwrap_or(directory);
    Ok(Some(format!("{directory}/v1_initial_schema.sql")))
}

/// Validate every table, independent of the SQL service filters in `outputs`.
/// The caller checks output path containment and collisions.
pub fn migrations(model: &Value, sql: &Value) -> Result<Vec<(String, String)>, String> {
    let mut outputs = Vec::new();
    let mut errors = Vec::new();
    for (key, dialect) in [("sqlite", Dialect::Sqlite), ("postgres", Dialect::Postgres)] {
        match migration_path(sql, key) {
            Ok(Some(path)) => outputs.push((path, dialect)),
            Ok(None) => {}
            Err(message) => errors.push(message),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let tables = schema::extract(model)
        .map_err(|e| format!("smithplates plugin failed SQL validation: {e}"))?;
    if tables.is_empty() || outputs.is_empty() {
        return Ok(Vec::new());
    }
    let ordered = schema::render_order(&tables);
    Ok(outputs
        .into_iter()
        .map(|(path, dialect)| (path, dialect.render(&tables, &ordered)))
        .collect())
}
