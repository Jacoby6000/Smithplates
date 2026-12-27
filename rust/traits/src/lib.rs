//! Embedded Smithy IDL for model assembly and supplemental checks for applied traits.

use serde_json::Value;

/// Version shared by the crate and the data archive.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

macro_rules! models {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_str!(concat!("../models/", $name)))),+]
    };
}

/// Register all `(filename, IDL)` pairs as imports before assembling the model.
pub const MODELS: &[(&str, &str)] = models![
    "smithplates.codegen.http.smithy",
    "smithplates.codegen.http.model-policies.smithy",
    "smithplates.codegen.http.client-bindings.smithy",
    "smithplates.codegen.sql.smithy",
    "smithplates.codegen.sql.service.smithy",
];

/// Check provider constraints beyond Smithy's selectors and member schemas.
///
/// Pass each fully qualified applied trait ID and its validated Smithy node.
/// Other traits pass through. Attach the target shape ID to any diagnostic.
pub fn validate_trait(id: &str, value: &Value) -> Result<(), String> {
    match id {
        "smithplates.codegen.http#httpProblem" if value["title"] == "" => {
            Err(format!("{id}.title must not be empty"))
        }
        "smithplates.codegen.http#httpStaticHeader" if value["name"] == "" => {
            Err(format!("{id}.name must not be empty"))
        }
        "smithplates.codegen.sql#sqlManualMigration" => validate_migration(id, value),
        "smithplates.codegen.sql#sqlDeriveSelect" => {
            let Some(projections) = value.get("projections") else {
                return Ok(());
            };
            if projections == "*" {
                return Ok(());
            }
            let list = projections.as_array().ok_or_else(|| {
                format!("{id}.projections must be \"*\" or a list of projections")
            })?;
            for (index, item) in list.iter().enumerate() {
                for field in ["alias", "source"] {
                    if !item[field].is_string() {
                        return Err(format!(
                            "{id}.projections[{index}].{field} must be a string"
                        ));
                    }
                }
                if let Some(aggregate) = item.get("aggregate")
                    && !aggregate.as_str().is_some_and(|name| {
                        ["sum", "count", "max", "min", "avg"]
                            .iter()
                            .any(|function| name.eq_ignore_ascii_case(function))
                    })
                {
                    return Err(format!(
                        "{id}.projections[{index}].aggregate must be sum, count, max, min or avg"
                    ));
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn identifier(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.trim_start_matches('_').is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn validate_migration(id: &str, value: &Value) -> Result<(), String> {
    let fields = value
        .as_object()
        .ok_or_else(|| format!("{id} must be an object"))?;
    for key in fields.keys() {
        if !matches!(key.as_str(), "version" | "tables" | "sqlite" | "postgres") {
            return Err(format!("{id}: unknown field {key}"));
        }
    }
    if !matches!(value["version"].as_i64(), Some(2..=2147483647)) {
        return Err(format!("{id}.version must be an Integer >= 2"));
    }
    let tables = value["tables"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{id}.tables must list the changed table shape IDs"))?;
    let mut seen = std::collections::BTreeSet::new();
    for table in tables {
        let name = table.as_str().unwrap_or_default();
        if !name
            .split_once('#')
            .is_some_and(|(ns, shape)| ns.split('.').all(identifier) && identifier(shape))
            || !seen.insert(name)
        {
            return Err(format!(
                "{id}.tables must contain distinct absolute table shape IDs"
            ));
        }
    }
    if !fields.contains_key("sqlite") && !fields.contains_key("postgres") {
        return Err(format!("{id} requires sqlite or postgres"));
    }
    for dialect in ["sqlite", "postgres"] {
        if let Some(action) = fields.get(dialect)
            && !action.as_object().is_some_and(|a| {
                a.len() == 1
                    && ["up", "performed"].iter().any(|k| {
                        a.get(*k)
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.trim().is_empty() && !s.contains('\0'))
                    })
            })
        {
            return Err(format!(
                "{id}.{dialect} requires exactly one nonblank up or performed string"
            ));
        }
    }
    Ok(())
}
