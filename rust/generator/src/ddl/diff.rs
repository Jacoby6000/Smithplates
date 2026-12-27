//! Compare the physical SQL projections, including effective traits on target shapes.
mod changes;

use super::{Dialect, Schema};
use crate::{deck, model};
use changes::Changes;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

pub(crate) const MANUAL: &str = "smithplates.codegen.sql#sqlManualMigration";
const DIALECTS: [(&str, Dialect); 2] =
    [("sqlite", Dialect::Sqlite), ("postgres", Dialect::Postgres)];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Config {
    baseline: String,
    version: i32,
    output_directory: String,
}

impl Config {
    pub(crate) fn parse(sql: &Value) -> Result<Self, String> {
        let config = Self::deserialize(&sql["migrationDiff"]).map_err(|e| e.to_string())?;
        if config.version < 2 {
            return Err("version must be an Integer >= 2".into());
        }
        for (field, path) in [
            ("baseline", &config.baseline),
            ("outputDirectory", &config.output_directory),
        ] {
            if path.trim().is_empty() {
                return Err(format!("{field} must be a nonblank relative path"));
            }
            deck::relative(path).map_err(|e| format!("{field}: {e}"))?;
        }
        let out = Path::new(&config.output_directory);
        if config.output_directory.ends_with(".sql") {
            return Err("outputDirectory must be a directory".into());
        }
        let mut enabled = false;
        for (key, _) in DIALECTS {
            if sql[key]["enable"] == true {
                enabled = true;
                if let Some(dir) = sql[key]["migrationLocation"].as_str() {
                    let snapshot = Path::new(dir.trim_end_matches('\\'));
                    if out.starts_with(snapshot) || snapshot.starts_with(out) {
                        return Err(format!(
                            "outputDirectory must be separate from {key}.migrationLocation"
                        ));
                    }
                }
            }
        }
        if !enabled {
            return Err("enable sqlite or postgres to generate migrations".into());
        }
        Ok(config)
    }

    fn load(&self, root: &Path) -> Result<Value, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let path = root
            .join(&self.baseline)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !path.starts_with(root) || !path.is_file() {
            return Err("expected a regular file under the project root".into());
        }
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        model::normalize(&serde_json::from_slice(&bytes).map_err(|e| e.to_string())?)
    }
}

// A single script owns the entire revision so SQL for renames, backfills and
// dependent tables cannot interleave with inferred statements.
fn recipe(model: &Value, version: i32) -> Result<Option<&Value>, String> {
    let mut found = None;
    for (id, shape) in model["shapes"].as_object().unwrap() {
        if let Some(node) = shape["traits"].get(MANUAL)
            && node["version"] == version
            && found.replace(node).is_some()
        {
            return Err(format!(
                "{id}: duplicate @sqlManualMigration for version {version}"
            ));
        }
    }
    Ok(found)
}

impl Schema<'_> {
    pub(crate) fn incremental(
        &self,
        model: &Value,
        sql: &Value,
        root: &Path,
    ) -> Result<Vec<(String, String)>, String> {
        let config = Config::parse(sql)?;
        let baseline_error = |e| {
            format!(
                "python.sql.migrationDiff baseline {:?}: {e}",
                config.baseline
            )
        };
        let baseline = config.load(root).map_err(baseline_error)?;
        let old = Schema::extract(&baseline).map_err(baseline_error)?;
        let changes = Changes::compare(
            &old.0,
            &self.0,
            &baseline,
            model,
            sql["postgres"]["enable"] == true,
        )?;
        let version = config.version;
        let manual = recipe(model, version)?;
        if let Some(node) = manual {
            if recipe(&baseline, version)?.is_some() {
                return Err(format!(
                    "@sqlManualMigration version {version} already exists in the baseline; choose a new version"
                ));
            }
            // Trait validation checked these types before schema extraction.
            let declared: BTreeSet<_> = node["tables"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect();
            if declared != changes.tables {
                return Err(format!(
                    "@sqlManualMigration version {version}: tables must match all changed table IDs {:?}; got {declared:?}",
                    changes.tables
                ));
            }
        }
        let mut files = Vec::new();
        let mut errors = Vec::new();
        for (key, dialect) in DIALECTS {
            if sql[key]["enable"] != true || changes.tables.is_empty() {
                continue;
            }
            let script = if let Some(action) = manual.and_then(|m| m.get(key)) {
                let Some(up) = action["up"].as_str() else {
                    // A performed migration is documentation only.
                    continue;
                };
                up.to_owned()
            } else if changes.unsafe_changes.is_empty() {
                changes.render(dialect, &old.0, &self.0)
            } else {
                errors.push(format!(
                    "{key}: {}. Add @sqlManualMigration on a structure with version {version}, tables {:?} and {key}: {{up: \"...\"}} or {key}: {{performed: \"...\"}}",
                    changes.unsafe_changes.join("; "), changes.tables
                ));
                continue;
            };
            files.push((
                format!(
                    "{}/{key}/v{version:010}_model_diff.sql",
                    config.output_directory
                ),
                script,
            ));
        }
        if errors.is_empty() {
            Ok(files)
        } else {
            Err(errors.join("\n"))
        }
    }
}
