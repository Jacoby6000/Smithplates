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
