//! Compose providers in configuration order and publish one checked artifact tree.
use crate::{Generation, Strategy, model};
use serde_json::Value;
use smithplates_http_core::{Backend, planner as http};
use smithplates_jpa_java::Generator as Java;
use smithplates_sql_core::{Backend as SqlBackend, Capabilities, planner as sql};
use smithplates_sql_python::Generator as Python;
use std::path::Path;

pub use smithplates_codegen_core::planner::Inspection;

pub(crate) const HTTP: [Backend; 3] = [
    smithplates_http_python::BACKEND,
    smithplates_http_typescript::BACKEND,
    smithplates_http_rust::BACKEND,
];

// An additional deck can refer to another language or feature by classpath.
pub(crate) fn asset(key: &str) -> Option<&'static [u8]> {
    if key == "python/src/telemetry/outputs.json" {
        return LEGACY_TELEMETRY.as_deref();
    }
    smithplates_codegen_core::asset(key)
        .or_else(|| HTTP.iter().find_map(|b| (b.asset)(key)))
        .or_else(|| Python::asset(key))
        .or_else(|| Java::asset(key))
}

// Old classpath references see the combined variants. The two providers
// supply the deck entries and resolve their own legacy helper paths.
static LEGACY_TELEMETRY: std::sync::LazyLock<Option<Vec<u8>>> = std::sync::LazyLock::new(|| {
    let load = |path| serde_json::from_slice::<Value>(asset(path)?).ok();
    let mut http = load("python/src/http/telemetry/outputs.json")?;
    let mut sql = load("python/src/db/telemetry/outputs.json")?;
    http["variants"]["sql"] = sql["variants"]["sql"].take();
    serde_json::to_vec_pretty(&http).ok()
});

fn http_page(key: &str) -> Option<&'static [u8]> {
    HTTP.iter().find_map(|b| (b.http_page)(key))
}

fn capabilities(language: &str) -> Capabilities {
    // A classpath deck can reference entity artifacts even on another backend.
    match language {
        Python::LANGUAGE => Capabilities::for_backend::<Python>(),
        Java::LANGUAGE => return Capabilities::for_backend::<Java>(),
        "rust" => Capabilities::default().with_service_check(|count| {
            if count > 1 {
                return Err(
                    "bundled Rust client requires exactly one selected service per output".into(),
                );
            }
            Ok(())
        }),
        _ => Capabilities::default(),
    }
    .with_shared_override(check_override)
}

fn check_override(
    artifact: &smithplates_codegen_core::deck::Artifact,
    original: &smithplates_codegen_core::deck::Artifact,
) -> Result<(), String> {
    <Java as SqlBackend>::check_override(artifact, original)
}

pub fn generate(
    model: &Value,
    config: &Value,
    root: &Path,
    mut inspect: Inspection<'_>,
    include: impl FnOnce(&mut Generation) -> Result<(), String>,
) -> Result<Generation, String> {
    let mut result = Generation::default();
    let mut python = Python::default();
    let mut java = Java::default();
    for (language, settings) in config.as_object().ok_or("invalid language settings")? {
        let strategy = Strategy::configured(language, settings, root)?.into();
        let sql_capabilities = capabilities(language);
        let backend = HTTP.iter().copied().find(|b| b.language == language);
        let target = http::Target {
            model,
            language,
            settings,
            root,
            backend,
            asset,
            http_page,
            check_override,
        };
        let http_strategy = settings["http"]
            .is_object()
            .then(|| target.strategy())
            .transpose()?;
        let sql = settings
            .get("sql")
            .map(|section| {
                sql::Schema::extract_with_normalize_and_capabilities(
                    model,
                    section,
                    root,
                    &mut result,
                    model::normalize,
                    sql_capabilities,
                )
            })
            .transpose()?;

        // A SQL deck can supply the only copy of a protected HTTP model.
        // Complete preflight before loading any page or include.
        let available = if http_strategy.is_some() {
            model::services(model, model::HTTP)?
        } else {
            Vec::new()
        };
        let (warnings, mut programs) = target.check(&available)?;
        if let Some(schema) = sql {
            let sql_target = sql::Target {
                language,
                settings,
                root,
                strategy: &strategy,
                asset,
                include: smithplates_http_core::deck::include,
                protection: programs.protection(),
            };
            schema.render(
                &sql_target,
                sql_capabilities,
                &mut result,
                &mut inspect,
                |output, result, inspect| match language.as_str() {
                    Python::LANGUAGE => python.render(output, result, inspect),
                    Java::LANGUAGE => java.render(output, result, inspect),
                    _ => http::run(
                        &output.plan,
                        output.artifacts,
                        backend,
                        &mut programs,
                        result,
                        inspect,
                    ),
                },
            )?;
        }
        if let Some(strategy) = http_strategy {
            result.warnings.extend(warnings);
            target.render(
                &available,
                &strategy,
                &mut programs,
                &mut result,
                &mut inspect,
            )?;
        }
    }
    include(&mut result)?;
    python.finish(&result)?;
    java.finish(&result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithplates_codegen_core::Lookup;
    use std::fs;

    #[test]
    fn legacy_telemetry_classpath_includes_both_database_helpers() {
        use smithplates_codegen_core::deck::{Directory, Source};

        let dir = Directory::Builtin("python/src/telemetry".into(), asset);
        let artifacts = dir
            .load()
            .unwrap()
            .expand(&dir, "sql", &["sql".into()], true)
            .unwrap();
        let names = ["_otel.py", "_otel_db.py", "_otel_db_metrics.py"];
        assert_eq!(artifacts.len(), names.len());
        for (artifact, name) in artifacts.iter().zip(names) {
            assert_eq!(artifact.path, format!("smithplates/codegen/{name}"));
            let expected = Python::asset(&format!("python/src/db/telemetry/{name}")).unwrap();
            assert!(matches!(&artifact.source, Source::Copy(bytes) if bytes == expected));
        }
    }

    fn check(root: &Path, dir: &Path, lookup: Lookup) {
        if dir.is_dir() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path != root.join("external") && !path.ends_with("__pycache__") {
                    check(root, &path, lookup);
                }
            }
        } else {
            let key = dir
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            assert!(
                lookup(&key) == Some(&fs::read(dir).unwrap()),
                "stale mirror: {key}"
            );
        }
    }

    #[test]
    fn editable_resources_match_the_linked_providers() {
        let root = if Path::new("resources").is_dir() {
            Path::new("resources")
        } else {
            Path::new("../../templates")
        };
        for language in ["java", "python", "rust", "typescript"] {
            let dir = root.join(language);
            check(root, &dir.join("base_config.json"), asset);
            check(root, &dir.join("src"), asset);
        }
        let pages = Path::new("templates");
        check(pages, pages, |key| {
            http_page(key)
                .or_else(|| smithplates_sql_python::resources::http_page(key))
                .or_else(|| smithplates_jpa_java::resources::http_page(key))
        });
    }
}
