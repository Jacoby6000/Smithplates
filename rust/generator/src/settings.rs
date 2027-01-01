//! Validate all configured languages before selecting a generator.
use serde_json::Value;
use smithplates_codegen_core::settings::{self, ContextRules, Language, LanguageRules};
use smithplates_jpa_java::Generator as Java;
use smithplates_sql_core::settings::Policy;
use smithplates_sql_python::Generator as Python;
use std::any::Any;

// Rust and TypeScript have no SQL renderer, but their settings may name shared
// HTTP model decks. Register policy markers so SQL validation keeps the legacy
// classpath-deck diagnostics and generated root namespace for those languages.
#[derive(Default)]
struct RustSql;
#[derive(Default)]
struct TypeScriptSql;

macro_rules! shared_sql_policy {
    ($name:ident, $language:literal) => {
        impl smithplates_sql_core::Backend for $name {
            const LANGUAGE: &'static str = $language;

            fn asset(_: &str) -> Option<&'static [u8]> {
                None
            }

            fn render(
                &mut self,
                _: smithplates_sql_core::Output<'_>,
                _: &mut smithplates_sql_core::Generation,
                _: &mut smithplates_sql_core::planner::Inspection<'_>,
            ) -> Result<(), String> {
                Ok(())
            }

            fn default_root_namespace(_: &Value) -> Option<&'static str> {
                Some("generated")
            }
        }
    };
}

shared_sql_policy!(RustSql, "rust");
shared_sql_policy!(TypeScriptSql, "typescript");

pub fn normalize(settings: &Value) -> Result<Value, String> {
    let mut policy = Policy::new()
        .with_backend::<Python>()
        .with_backend::<Java>()
        .with_backend::<RustSql>()
        .with_backend::<TypeScriptSql>();
    settings::normalize_with_context(
        settings,
        &[
            smithplates_sql_core::settings::SQL,
            smithplates_http_core::settings::HTTP,
        ],
        &RULES,
        &mut policy,
    )
}

/// `settings` is one language block. Missing targets never need helpers.
pub fn instrumented(settings: &Value, role: &str) -> bool {
    smithplates_http_core::settings::instrumented(settings, role)
        || smithplates_sql_core::settings::instrumented(settings, role)
}

fn language_key(language: &mut Language<'_>, path: &str, key: &str, value: &mut Value) -> bool {
    (smithplates_sql_core::settings::RULES.key)(language, path, key, value)
        || (smithplates_http_core::settings::RULES.key)(language, path, key, value)
}

fn language_finish(language: &mut Language<'_>, path: &str, config: &mut Value) {
    // SQL policy validates Python language telemetry and rejects Python-only
    // keys on other languages with the same diagnostics as the HTTP rules.
    (smithplates_sql_core::settings::RULES.finish)(language, path, config)
}

fn language_unknown(path: &str, key: &str) -> Option<String> {
    (smithplates_http_core::settings::RULES.unknown)(path, key)
        .or_else(|| (smithplates_sql_core::settings::RULES.unknown)(path, key))
}

fn context_expected(context: &mut dyn Any) -> Option<String> {
    (smithplates_sql_core::settings::RULES.context?.expected)(context)
}

fn context_unknown(context: &mut dyn Any, path: &str, key: &str) -> Option<String> {
    (smithplates_sql_core::settings::RULES.context?.unknown)(context, path, key)
}

fn context_rejected(context: &mut dyn Any, id: &str) -> Option<String> {
    (smithplates_sql_core::settings::RULES.context?.rejected)(context, id)
}

const RULES: LanguageRules = LanguageRules {
    key: language_key,
    finish: language_finish,
    unknown: language_unknown,
    expected: "`templateSourcesDirectory` for bundled languages, or Python-only `openTelemetry`",
    rejected: &[(
        "openTelemetry",
        "smithplates.openTelemetry must be under smithplates.python",
    )],
    context: Some(ContextRules {
        expected: context_expected,
        unknown: context_unknown,
        rejected: context_rejected,
    }),
};

#[cfg(test)]
mod tests;
