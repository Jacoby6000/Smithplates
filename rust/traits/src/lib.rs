//! Embedded Smithy IDL for model assembly and supplemental checks for applied traits.

use serde_json::Value;

/// Version shared by the crate and the data archive.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Register all `(filename, IDL)` pairs as imports before assembling the model.
pub const MODELS: &[(&str, &str)] = &[
    smithplates_http_traits::MODELS[0],
    smithplates_http_traits::MODELS[1],
    smithplates_http_traits::MODELS[2],
    smithplates_sql_traits::MODELS[0],
    smithplates_sql_traits::MODELS[1],
];

/// Check provider constraints beyond Smithy's selectors and member schemas.
///
/// Pass each fully qualified applied trait ID and its validated Smithy node.
/// Other traits pass through. Attach the target shape ID to any diagnostic.
pub fn validate_trait(id: &str, value: &Value) -> Result<(), String> {
    smithplates_http_traits::validate_trait(id, value)?;
    smithplates_sql_traits::validate_trait(id, value)
}
