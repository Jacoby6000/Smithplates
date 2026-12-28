//! Schema validation, initial snapshots and forward SQL migrations.

pub(crate) mod diff;
mod render;
pub(crate) mod schema;
pub(crate) use schema::UuidSources;
#[cfg(test)]
mod tests;

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Sqlite,
    Postgres,
}

impl schema::Column<'_> {
    pub(crate) fn validate_postgres_reference(
        &self,
        table: &str,
        parent: &str,
        target: &Self,
    ) -> Result<(), String> {
        if Dialect::Postgres.storage(&self.kind) != Dialect::Postgres.storage(&target.kind) {
            return Err(format!(
                "{table}${}: PostgreSQL foreign key type differs from {parent}${}; explicitly match the referenced SQL type along the foreign key chain",
                self.member, target.member
            ));
        }
        Ok(())
    }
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

/// Physical tables are validated independently of service and dialect selection.
pub(crate) struct Schema<'a> {
    tables: Vec<schema::Table<'a>>,
    pub sources: std::rc::Rc<UuidSources<'a>>,
}

impl<'a> Schema<'a> {
    pub fn extract(model: &'a Value) -> Result<Self, String> {
        Self::extract_for(model, schema::Revision::Current)
    }

    fn extract_for(model: &'a Value, revision: schema::Revision) -> Result<Self, String> {
        let mut sources = UuidSources::default();
        let tables = schema::extract(model, &mut sources, revision)
            .map_err(|e| format!("smithplates plugin failed SQL validation: {e}"))?;
        Ok(Self {
            tables,
            sources: sources.into(),
        })
    }

    pub fn tables(&self) -> &[schema::Table<'a>] {
        &self.tables
    }

    pub fn migrations(&self, sql: &Value) -> Result<Vec<(String, String)>, String> {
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
        let tables = self.tables();
        if tables.is_empty() || outputs.is_empty() {
            return Ok(Vec::new());
        }
        let ordered = schema::render_order(tables);
        Ok(outputs
            .into_iter()
            .map(|(path, dialect)| (path, dialect.render(tables, &ordered)))
            .collect())
    }
}

#[cfg(test)]
fn migrations(model: &Value, sql: &Value) -> Result<Vec<(String, String)>, String> {
    Schema::extract(model)?.migrations(sql)
}
