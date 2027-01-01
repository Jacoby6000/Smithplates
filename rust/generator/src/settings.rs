//! Validate all configured languages before selecting a generator.
use serde_json::Value;
use smithplates_codegen_core::settings::{self, Language, LanguageRules};
use smithplates_http_core::settings as http;
use smithplates_jpa_java::Generator as Java;
use smithplates_sql_core::settings::{self as sql, Policy};
use smithplates_sql_python::Generator as Python;

pub fn normalize(settings: &Value) -> Result<Value, String> {
    let mut policy = Policy::new()
        .with_backend::<Python>()
        .with_backend::<Java>();
    // SQL output may use a shared HTTP model deck. The exact SQL backend
    // takes precedence over defaults for a shared language.
    for backend in crate::planner::HTTP {
        policy = policy.with_shared_language(backend.language, "generated");
    }
    settings::normalize_with_context(settings, &[sql::SQL, http::HTTP], &RULES, &mut policy)
}

/// `settings` is one language block. Missing targets never need helpers.
pub fn instrumented(settings: &Value, role: &str) -> bool {
    http::instrumented(settings, role) || sql::instrumented(settings, role)
}

fn language_key(language: &mut Language<'_>, path: &str, key: &str, value: &mut Value) -> bool {
    (sql::RULES.key)(language, path, key, value) || (http::RULES.key)(language, path, key, value)
}

// Validate inherited telemetry once, using the registered Python policy.
const RULES: LanguageRules = LanguageRules {
    key: language_key,
    ..sql::RULES
};

#[cfg(test)]
mod tests;
