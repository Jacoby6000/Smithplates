use serde_json::{Value, json};
use smithplates_traits::{MODELS, VERSION, validate_trait};
use std::{
    env, fs,
    path::Path,
    process::{Command, Output},
};

fn success(command: &mut Command) -> Output {
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(output.status.success(), "{command:?}: {output:?}");
    output
}

fn import_archive(root: &Path) {
    success(
        Command::new("python3")
            .args(["package.py", "--output"])
            .arg(root),
    );
    let base = format!("smithplates-traits-{VERSION}");
    success(
        Command::new("python3")
            .args(["-m", "zipfile", "-e"])
            .arg(root.join(format!("{base}.zip")))
            .arg(root),
    );
    fs::rename(root.join(base).join("models"), root.join("traits")).unwrap();
    for &(name, idl) in MODELS {
        assert_eq!(
            fs::read_to_string(root.join("traits").join(name)).unwrap(),
            idl
        );
    }
}

fn isolated(cli: &str, root: &Path) -> Command {
    let mut command = Command::new(cli);
    command
        .current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env("PATH", env::var_os("PATH").unwrap());
    command
}

fn assemble(cli: &str, java: bool) -> Value {
    let target = Path::new("../../target");
    fs::create_dir_all(target).unwrap();
    let tmp = tempfile::tempdir_in(target.canonicalize().unwrap()).unwrap();
    let root = tmp.path();
    if java {
        let version = success(isolated(cli, root).arg("--version"));
        assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), "1.71.0");
        import_archive(root);
    } else {
        fs::create_dir(root.join("traits")).unwrap();
        for &(name, idl) in MODELS {
            fs::write(root.join("traits").join(name), idl).unwrap();
        }
    }
    for feature in ["api", "db"] {
        let source = Path::new("../../example/petstore-smithy-spec/petstore").join(feature);
        fs::create_dir(root.join(feature)).unwrap();
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().is_some_and(|ext| ext == "smithy") {
                fs::copy(entry.path(), root.join(feature).join(entry.file_name())).unwrap();
            }
        }
    }
    let config = json!({
        "version":"1.0",
        "imports":["traits"],
        "sources":["api", "db", "checks.smithy"],
        "plugins":{"model":{}}
    });
    fs::write(root.join("smithy-build.json"), config.to_string()).unwrap();
    let checks = root.join("checks.smithy");
    fs::write(&checks, include_str!("provider.smithy")).unwrap();
    let mut build = isolated(cli, root);
    build.args(["build", "--plugin", "model", "-c", "smithy-build.json"]);
    success(&mut build);
    let model: Value = serde_json::from_slice(
        &fs::read(root.join("build/smithy/source/model/model.json")).unwrap(),
    )
    .unwrap();
    check_traits(&model["shapes"]);
    fs::write(checks, include_str!("invalid.smithy")).unwrap();
    let invalid = build.output().unwrap();
    assert!(!invalid.status.success(), "{invalid:?}");
    let diagnostics = String::from_utf8_lossy(&invalid.stderr);
    for shape in [
        "checks#WrongTarget",
        "checks#WrongLength",
        "checks#BadCookie",
        "checks#MissingTables",
    ] {
        assert!(diagnostics.contains(shape), "{invalid:?}");
    }
    model
}

fn check_traits(shapes: &Value) {
    let migration = "smithplates.codegen.sql#sqlManualMigration";
    validate_trait(migration, &shapes["checks#RetireOld"]["traits"][migration]).unwrap();
    for (id, member, default) in [
        (
            "smithplates.codegen.http#httpService",
            "serialization",
            "json",
        ),
        (
            "smithplates.codegen.http#httpProblem",
            "type",
            "about:blank",
        ),
        (
            "smithplates.codegen.sql#sqlDeriveSelect",
            "projections",
            "*",
        ),
        ("smithplates.codegen.sql#sqlSelectJoin", "type", "inner"),
    ] {
        assert_eq!(
            shapes[id]["members"][member]["traits"]["smithy.api#default"], default,
            "{id}${member}"
        );
    }
    assert_eq!(
        shapes["petstore.api#Petstore"]["traits"]["smithplates.codegen.http#httpService"],
        json!({})
    );
    assert_eq!(
        shapes["petstore.api#HealthCheckOutput"]["traits"]["smithplates.codegen.http#httpStaticHeader"],
        json!({"name":"Cache-Control", "value":"no-store"})
    );
    assert_eq!(
        shapes["petstore.db#Pet"]["members"]["name"]["traits"]["smithplates.codegen.sql#sqlVarchar"],
        json!({"maxLength":64})
    );
    assert_eq!(
        shapes["petstore.db#GetCategoryRecord"]["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"],
        json!({"targetTable":"petstore.db#Category","joins":[{"table":"petstore.db#Store","tableAlias":"s"}]})
    );
    assert_eq!(
        shapes["checks#Policy"]["traits"]["smithplates.codegen.http#modelPolicy"],
        json!({"strictTypes":true,"unknownFields":"forbid"})
    );
    assert_eq!(
        shapes["checks#Empty"]["traits"]["smithplates.codegen.http#emptySuccess"],
        json!({})
    );
    for (target, id) in [
        ("checks#Header", "smithplates.codegen.http#httpStaticHeader"),
        ("checks#Problem", "smithplates.codegen.http#httpProblem"),
        ("checks#Query", "smithplates.codegen.sql#sqlDeriveSelect"),
    ] {
        let value = &shapes[target]["traits"][id];
        assert!(validate_trait(id, value).is_err(), "{target}: {value}");
    }
}

fn java_model() -> Value {
    let java = env::var("SMITHY").unwrap_or_else(|_| "smithy".into());
    assemble(&java, true)
}

#[test]
#[ignore = "requires Python 3.11+ and Smithy CLI 1.71.0"]
fn clean_java() {
    java_model();
}

#[test]
#[ignore = "requires the Java test tools and SMITHY_RUST_CLI"]
fn java_and_rust() {
    let host = env::var("SMITHY_RUST_CLI").expect("set SMITHY_RUST_CLI to a Rust Smithy CLI");
    let java = java_model();
    let rust = assemble(&host, false);
    let expected = java["shapes"].as_object().unwrap();
    assert_eq!(rust["shapes"].as_object().unwrap().len(), expected.len());
    for (id, shape) in expected {
        assert_eq!(shape, &rust["shapes"][id], "{id}");
    }
}
