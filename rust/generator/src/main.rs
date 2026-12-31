use serde_json::Value;
use smithplates::providers::Composition;
use smithplates_codegen_core::{Generation, cli};
use std::path::Path;
use std::process::ExitCode;

mod staged;

fn main() -> ExitCode {
    cli::run_with(
        "smithplates",
        env!("CARGO_PKG_VERSION"),
        Some(smithplates::openapi::transform),
        generate,
        inspect,
    )
}

fn generate(model: Value, settings: &Value, root: &Path) -> Result<Option<Generation>, String> {
    let composition = Composition::new(settings, root)?;
    let mut staged = staged::Staged::new();
    let generation = composition.generate_owned(model, |request| staged.load(request))?;
    // A documented drop of the last table can leave no snapshot or forward SQL.
    if generation.artifacts.is_empty()
        && generation.warnings.is_empty()
        && composition
            .bundled()
            .is_some_and(|g| g.migration_diff_enabled())
    {
        return Ok(None);
    }
    Ok(Some(generation))
}

fn inspect(model: Value, settings: &Value, root: &Path, path: &str) -> Result<Value, String> {
    Composition::new(settings, root)?
        .bundled()
        .ok_or("inspection requires a bundled target")?
        .inspect_owned(model, path)
        .map_err(|e| e.to_string())
}
