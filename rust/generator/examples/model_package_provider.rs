//! Local provider fixture driven by staged HTTP and SQL feature-core model packages.
//!
//! This example calls the standalone provider crates directly. It does not use
//! the aggregate `smithplates` CLI or library executable.

use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HTTP_MODELS: [&str; 3] = [
    "smithplates.codegen.http.client-bindings.smithy",
    "smithplates.codegen.http.model-policies.smithy",
    "smithplates.codegen.http.smithy",
];
const SQL_MODELS: [&str; 2] = [
    "smithplates.codegen.sql.service.smithy",
    "smithplates.codegen.sql.smithy",
];

struct Args {
    http_package: PathBuf,
    sql_package: PathBuf,
    output: PathBuf,
}

fn parse_args() -> Result<Args, String> {
    let mut http_package = None;
    let mut sql_package = None;
    let mut output = None;
    let mut args = env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--http-package" => http_package = Some(PathBuf::from(value)),
            "--sql-package" => sql_package = Some(PathBuf::from(value)),
            "--output" => output = Some(PathBuf::from(value)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        http_package: http_package.ok_or("missing --http-package")?,
        sql_package: sql_package.ok_or("missing --sql-package")?,
        output: output.ok_or("missing --output")?,
    })
}

fn load_models(
    directory: &Path,
    names: &[&str],
    namespace: &str,
    anchors: &[(&str, &[&str])],
    models: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    for name in names {
        let path = directory.join(name);
        let metadata =
            fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        if !metadata.file_type().is_file() {
            return Err(format!("expected a regular model file: {}", path.display()));
        }
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|error| format!("{name}: invalid UTF-8: {error}"))?;
        if !text.contains("$version: \"2.0\"") || !text.contains(&format!("namespace {namespace}"))
        {
            return Err(format!("{name}: unexpected Smithy header"));
        }
        if let Some((_, declarations)) = anchors.iter().find(|(model, _)| *model == *name) {
            for declaration in *declarations {
                if !text.contains(declaration) {
                    return Err(format!(
                        "{name}: missing canonical declaration {declaration:?}"
                    ));
                }
            }
        }
        models.insert((*name).to_string(), bytes);
    }
    Ok(())
}

const HTTP_ANCHORS: [(&str, &[&str]); 3] = [
    (
        "smithplates.codegen.http.client-bindings.smithy",
        &[
            "structure jsonRoot",
            "string multipartFile",
            "structure emptySuccess",
            "structure omitUnset",
        ],
    ),
    (
        "smithplates.codegen.http.model-policies.smithy",
        &[
            "structure modelPolicy",
            "enum UnknownFieldPolicy",
            "structure explicitNull",
        ],
    ),
    (
        "smithplates.codegen.http.smithy",
        &[
            "enum HttpSerializationFormat",
            "structure httpService",
            "structure httpCookieAuth",
            "structure websocket",
            "string signedBy",
            "structure httpStaticHeader",
            "structure httpProblem",
            "structure optionalRouteGroups",
            "structure nativeResponses",
        ],
    ),
];

const SQL_ANCHORS: [(&str, &[&str]); 2] = [
    (
        "smithplates.codegen.sql.service.smithy",
        &[
            "structure DerivedStruct",
            "structure sqlDeriveSelect",
            "structure sqlService",
        ],
    ),
    (
        "smithplates.codegen.sql.smithy",
        &[
            "structure sqlTable",
            "structure sqlPrimaryKey",
            "structure sqlManualMigration",
        ],
    ),
];

fn load_packages(args: &Args) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut models = BTreeMap::new();
    load_models(
        &args.http_package,
        &HTTP_MODELS,
        "smithplates.codegen.http",
        &HTTP_ANCHORS,
        &mut models,
    )?;
    load_models(
        &args.sql_package,
        &SQL_MODELS,
        "smithplates.codegen.sql",
        &SQL_ANCHORS,
        &mut models,
    )?;
    if models.len() != 5 {
        return Err("expected all five HTTP and SQL models".to_string());
    }
    Ok(models)
}

fn fixture_model() -> Value {
    json!({"smithy":"2.0","shapes":{
        "example#Inventory":{
            "type":"service","version":"1",
            "operations":[{"target":"example#Read"}],
            "traits":{
                "smithplates.codegen.http#httpService":{},
                "smithplates.codegen.sql#sqlService":{}
            }
        },
        "example#Read":{
            "type":"operation",
            "input":{"target":"smithy.api#Unit"},
            "output":{"target":"example#Item"},
            "traits":{
                "smithy.api#readonly":{},
                "smithy.api#tags":["items"],
                "smithy.api#http":{"method":"GET","uri":"/item","code":200}
            }
        },
        "example#Item":{
            "type":"structure",
            "traits":{
                "smithplates.codegen.http#modelPolicy":{"strictTypes":true},
                "smithplates.codegen.sql#sqlTable":{"name":"items"}
            },
            "members":{
                "title":{
                    "target":"smithy.api#String",
                    "traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}
                }
            }
        }
    }})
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
    let _models = load_packages(args)?;
    let model = fixture_model();
    let root = args.output.as_path();
    fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let http_python = smithplates_http_python::generate(
        &model,
        &json!({"python":{"http":{
            "client":{"httpLibrary":"httpx"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-python: {error}"))?;
    let sql_python = smithplates_sql_python::generate(
        &model,
        &json!({"python":{"sql":{
            "outputs":[{"sourceOutputDir":"sql","testOutputDir":"sql_tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("sql-python: {error}"))?;
    let http_typescript = smithplates_http_typescript::generate(
        &model,
        &json!({"typescript":{"http":{
            "client":{"httpLibrary":"fetch"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-typescript: {error}"))?;
    let http_rust = smithplates_http_rust::generate(
        &model,
        &json!({"rust":{"http":{
            "client":{"httpLibrary":"reqwest"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("http-rust: {error}"))?;
    let sql_java = smithplates_jpa_java::generate(
        &model,
        &json!({"java":{"sql":{
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}}),
        Path::new("."),
    )
    .map_err(|error| format!("jpa-java: {error}"))?;
    let mut total = 0;
    total += write_tree(&root.join("http-python"), http_python.artifacts)?;
    total += write_tree(&root.join("sql-python"), sql_python.artifacts)?;
    total += write_tree(&root.join("http-typescript"), http_typescript.artifacts)?;
    total += write_tree(&root.join("http-rust"), http_rust.artifacts)?;
    total += write_tree(&root.join("jpa-java"), sql_java.artifacts)?;
    println!("Generated {total} provider files from five staged models.");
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
