//! Local provider fixture driven by a projected Smithy AST.
//!
//! The model comes from `scripts/distribution/model_packages.py`, which imports
//! staged HTTP and SQL feature-core model packages through the pinned Smithy
//! CLI before invoking this example. This example calls standalone provider
//! crates directly and never uses the aggregate `smithplates` executable.

use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

struct Args {
    model: PathBuf,
    output: PathBuf,
}

fn parse_args() -> Result<Args, String> {
    let mut model = None;
    let mut output = None;
    let mut args = env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--model" => model = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        model: model.ok_or("missing --model")?,
        output: output.ok_or("missing --output")?,
    })
}

fn write_tree<I>(root: &Path, artifacts: I) -> Result<usize, String>
where
    I: IntoIterator<Item = (PathBuf, Vec<u8>)>,
{
    let mut count = 0;
    for (relative, bytes) in artifacts {
        let path = root.join(&relative);
        let parent = path.parent().ok_or("generated path has no parent")?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        count += 1;
    }
    if count == 0 {
        return Err(format!(
            "provider generated no files under {}",
            root.display()
        ));
    }
    Ok(count)
}

fn run(args: &Args) -> Result<(), String> {
    let file = fs::File::open(&args.model)
        .map_err(|error| format!("{}: {error}", args.model.display()))?;
    let model: Value = serde_json::from_reader(file)
        .map_err(|error| format!("{}: {error}", args.model.display()))?;
    if model["shapes"].as_object().is_none() {
        return Err(format!(
            "{}: expected a projected Smithy AST",
            args.model.display()
        ));
    }
    let output = args.output.as_path();
    fs::create_dir_all(output).map_err(|error| format!("{}: {error}", output.display()))?;
    let http_python = smithplates_http_python::generate(
        &model,
        &serde_json::json!({"python":{"http":{
            "client":{"httpLibrary":"httpx"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-python: {error}"))?;
    let sql_python = smithplates_sql_python::generate(
        &model,
        &serde_json::json!({"python":{"sql":{
            "outputs":[{"sourceOutputDir":"sql","testOutputDir":"sql_tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("sql-python: {error}"))?;
    let http_typescript = smithplates_http_typescript::generate(
        &model,
        &serde_json::json!({"typescript":{"http":{
            "client":{"httpLibrary":"fetch"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-typescript: {error}"))?;
    let http_rust = smithplates_http_rust::generate(
        &model,
        &serde_json::json!({"rust":{"http":{
            "client":{"httpLibrary":"reqwest"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-rust: {error}"))?;
    let sql_java = smithplates_jpa_java::generate(
        &model,
        &serde_json::json!({"java":{"sql":{
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("jpa-java: {error}"))?;
    let mut total = 0;
    total += write_tree(&output.join("http-python"), http_python.artifacts)?;
    total += write_tree(&output.join("sql-python"), sql_python.artifacts)?;
    total += write_tree(&output.join("http-typescript"), http_typescript.artifacts)?;
    total += write_tree(&output.join("http-rust"), http_rust.artifacts)?;
    total += write_tree(&output.join("jpa-java"), sql_java.artifacts)?;
    println!("Generated {total} provider files from projected model.");
    Ok(())
}

fn main() -> ExitCode {
    match parse_args().and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("model_package_provider: {error}");
            ExitCode::FAILURE
        }
    }
}
