//! Validate all configured languages before selecting a generator.
use serde_json::Value;
pub use smithplates_codegen_core::settings::instrumented;

pub fn normalize(settings: &Value) -> Result<Value, String> {
    smithplates_codegen_core::settings::normalize_with(
        settings,
        Some(smithplates_http_core::settings::http),
        Some(&smithplates_sql_core::settings::SQL),
    )
}

#[cfg(test)]
mod tests;
