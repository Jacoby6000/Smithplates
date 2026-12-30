use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::tempdir;

const BIN: &str = env!("CARGO_BIN_EXE_smithplates");
const MODEL: &str = r##"{"smithy":"2.0","shapes":{
    "catalog#Catalog":{"type":"service","version":"1",
        "operations":[{"target":"catalog#Read"}],"traits":{"smithplates.codegen.http#httpService":{}}},
    "catalog#Read":{"type":"operation","input":{"target":"smithy.api#Unit"},
        "output":{"target":"catalog#Item"},"traits":{"smithy.api#readonly":{},
        "smithy.api#tags":["items"],"smithy.api#http":{"method":"GET","uri":"/items","code":200}}},
    "catalog#Item":{"type":"structure","members":{
        "title":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}},
        "count":{"target":"smithy.api#Integer"}}}
}}"##;

fn settings(source: &str) -> Value {
    json!({"typescript":{"http":{"client":{"httpLibrary":"fetch"},"outputs":[{
        "services":["catalog#Catalog"], "sourceOutputDir":source, "testOutputDir":"tests"
    }]}}})
}

fn command(cwd: &Path) -> Command {
    let mut command = Command::new(BIN);
    command.current_dir(cwd);
    for key in [
        "SMITHY_ROOT_DIR",
        "SMITHY_PLUGIN_DIR",
        "SMITHY_INCLUDES_PRELUDE",
        "SMITHY_PROVIDER_OUTPUTS",
    ] {
        command.env_remove(key);
    }
    command
}

fn pipe(command: &mut Command, input: &str) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if !input.is_empty() {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.stdout.is_empty(), "{output:?}");
    output
}

fn success(output: Output) {
    assert!(output.status.success(), "{output:?}");
}

fn failure(output: Output, context: &str) {
    let diagnostic = String::from_utf8(output.stderr).unwrap();
    assert!(!output.status.success(), "unexpected success: {diagnostic}");
    assert!(
        diagnostic.starts_with("smithplates:") && diagnostic.contains(context),
        "{diagnostic}"
    );
    assert!(!diagnostic.contains("panicked"), "{diagnostic}");
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let name = PathBuf::from(entry.file_name());
        assert!(!name.to_string_lossy().starts_with(".smithplates-"));
        if entry.file_type().unwrap().is_dir() {
            for (child, bytes) in files(&entry.path()) {
                result.insert(name.join(child), bytes);
            }
        } else {
            assert!(entry.file_type().unwrap().is_file());
            result.insert(name, fs::read(entry.path()).unwrap());
        }
    }
    result
}

#[test]
fn combines_provider_files_with_bundled_targets_before_publication() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let incoming = root.join("incoming");
    fs::create_dir_all(incoming.join("codec/src")).unwrap();
    fs::create_dir_all(incoming.join("report")).unwrap();
    fs::write(incoming.join("codec/src/bytes"), [0xff, 0, 12]).unwrap();
    fs::write(incoming.join("report/count"), b"1").unwrap();
    let providers = json!({
        "codec": {"output":"wire","settings":{"root":"catalog#Item"}},
        "report": {"output":"stats","settings":{}}
    });
    let generate = |config: &Value| {
        fs::write(root.join("settings.json"), config.to_string()).unwrap();
        pipe(
            command(&root)
                .env("SMITHY_PROVIDER_OUTPUTS", &incoming)
                .args(["--settings", "settings.json", "--output", "out"]),
            MODEL,
        )
    };
    success(generate(&json!({"providers":providers})));
    let output = root.join("out");
    let mut expected = files(&output);
    assert_eq!(expected.len(), 2);
    assert_eq!(expected[Path::new("wire/src/bytes")], [0xff, 0, 12]);
    assert_eq!(expected[Path::new("stats/count")], b"1");
    let mut config = settings("src");
    let builtin =
        smithplates::generate(&serde_json::from_str(MODEL).unwrap(), &config, &root).unwrap();
    let conflict = builtin
        .artifacts
        .keys()
        .find(|path| path.starts_with("src"))
        .unwrap()
        .clone();
    expected.extend(builtin.artifacts);
    config["providers"] = providers;
    success(generate(&config));
    assert_eq!(files(&output), expected);
    config["providers"]["codec"]["output"] = json!("Src");
    failure(generate(&config), "path collision");
    assert_eq!(files(&output), expected);
    config["providers"]["codec"]["output"] = json!("src");
    let staged = incoming
        .join("codec")
        .join(conflict.strip_prefix("src").unwrap());
    fs::create_dir_all(staged.parent().unwrap()).unwrap();
    fs::write(&staged, "different").unwrap();
    fs::write(incoming.join("report/count"), b"2").unwrap();
    failure(generate(&config), "path collision");
    assert_eq!(files(&output), expected);
}

#[test]
fn refuses_unresolved_or_ambiguous_providers_before_writing() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let selection = json!({"output":"cli","settings":{}});
    for (providers, context) in [
        (json!({}), "nonempty"),
        (json!({"smithplates":selection}), "recursive"),
        (json!({"a::b":selection}), "provider ID"),
        (json!({"../outside":selection}), "provider ID"),
        (
            json!({"a":selection,"b":{"output":"CLI","settings":{}}}),
            "duplicate provider output",
        ),
        (
            json!({"a":{"output":"café","settings":{}},"b":{"output":"cafe\u{301}","settings":{}}}),
            "duplicate provider output",
        ),
        (
            json!({"a":{"settings":{},"output":"../outside"}}),
            "portable directory",
        ),
        (
            json!({"a":{"settings":{},"output":"COM1.txt"}}),
            "portable directory",
        ),
        (
            json!({"a":{"path":"tool","output":"cli","settings":{}}}),
            "requires only",
        ),
        (json!({"a":selection}), "missing staged outputs"),
    ] {
        fs::write(
            root.join("settings.json"),
            json!({"providers":providers}).to_string(),
        )
        .unwrap();
        failure(
            pipe(
                command(&root).args(["--settings", "settings.json", "--output", "out"]),
                MODEL,
            ),
            context,
        );
        assert!(!root.join("out").exists());
    }
}

#[test]
#[cfg(any(unix, windows))]
fn rejects_links_in_provider_results() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let files = root.join("incoming/codec");
    fs::create_dir_all(&files).unwrap();
    let config = root.join("settings.json");
    fs::write(
        &config,
        r#"{"providers":{"codec":{"output":"wire","settings":{}}}}"#,
    )
    .unwrap();
    let generate = || {
        pipe(
            command(&root)
                .env("SMITHY_PROVIDER_OUTPUTS", root.join("incoming"))
                .args(["--settings", "settings.json", "--output", "out"]),
            MODEL,
        )
    };
    let link = files.join("data");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&config, &link).unwrap();
        failure(generate(), "provider link");
        fs::remove_file(&link).unwrap();
    }
    fs::hard_link(&config, &link).unwrap();
    failure(generate(), "provider hard link");
    assert!(!root.join("out").exists());
}

#[test]
#[ignore = "requires uv and both Python harness locks"]
fn python_model_validation_across_locks() {
    let project = tempdir().unwrap();
    let root = project.path();
    let settings = json!({"python":{"http":{
        "client":{"httpLibrary":"httpx"},
        "outputs":[{"sourceOutputDir":"src/generated","testOutputDir":"tests"}]
    }}});
    fs::write(root.join("settings.json"), settings.to_string()).unwrap();
    success(pipe(
        command(root).args(["--settings", "settings.json", "--output", "out"]),
        MODEL,
    ));
    let src = root.join("out/src");
    fs::write(
        src.join("check_validation.py"),
        include_str!("check_validation.py"),
    )
    .unwrap();

    let harnesses = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../language-test-harnesses");
    let python = |name: &str| {
        root.join(name).join(if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        })
    };
    let run = |name: &str| {
        let mut cmd = Command::new(python(name));
        cmd.current_dir(&src)
            .arg("-B")
            .env_remove("MYPYPATH")
            .env_remove("PYTHONPATH")
            .env("PYTHONOPTIMIZE", "0");
        cmd
    };
    for name in ["python", "python-otel"] {
        success(
            Command::new("uv")
                .current_dir(harnesses.join(name))
                .env("UV_PROJECT_ENVIRONMENT", root.join(name))
                .args(["sync", "--locked", "--all-extras"])
                .output()
                .unwrap(),
        );
        success(
            run("python")
                .args(["-m", "mypy", "--explicit-package-bases", "--config-file"])
                .arg(harnesses.join("python/pyproject.toml"))
                .arg("--python-executable")
                .arg(python(name))
                .arg("--cache-dir")
                .arg(root.join(format!("mypy-{name}")))
                .args(["generated", "check_validation.py"])
                .output()
                .unwrap(),
        );
        success(run(name).arg("check_validation.py").output().unwrap());
    }
}

#[test]
fn inspect_uses_the_planned_view_without_publishing_or_evaluating() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let mut config = settings("src");
    config["typescript"]["enableExternalTemplates"] = true.into();
    config["typescript"]["http"]["client"]["additionalTemplatesDirectory"] = "views".into();
    fs::write(root.join("config.json"), config.to_string()).unwrap();
    fs::create_dir(root.join("views")).unwrap();
    fs::write(
        root.join("views/outputs.json"),
        json!({"shared":[{
            "id":"example","artifactKind":"src","binding":{"type":"operation"},
            "template":"example.txt","outputPath":"{{operationName}}.txt"
        }]})
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("views/example.txt"), "{{ operation.unknown }}").unwrap();
    fs::write(root.join("input.json"), MODEL).unwrap();
    let output = command(root)
        .args(["config.json", "--inspect", "src/Read.txt"])
        .stdin(fs::File::open(root.join("input.json")).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    let context = &result[0];
    assert_eq!(context["types"]["operation"], "Operation");
    assert_eq!(
        context["values"]["operation"]["output"]["fields"][0]["name"],
        "title"
    );
    assert_eq!(context["values"]["service"]["name"], "Catalog");
    assert_eq!(context["values"]["operation"]["tags"], json!(["items"]));
    assert!(context["values"].get("model").is_none());
    failure(
        pipe(
            command(root).args(["config.json", "--inspect", "missing"]),
            MODEL,
        ),
        "no template",
    );
    failure(pipe(command(root).arg("config.json"), MODEL), "unknown");
    config["providers"] = json!({"extra":{"output":"files","settings":{}}});
    fs::write(root.join("config.json"), config.to_string()).unwrap();
    let mixed = command(root)
        .args(["config.json", "--inspect", "src/Read.txt"])
        .stdin(fs::File::open(root.join("input.json")).unwrap())
        .output()
        .unwrap();
    assert!(mixed.status.success(), "{mixed:?}");
    assert_eq!(mixed.stdout, output.stdout);
    config.as_object_mut().unwrap().remove("typescript");
    fs::write(root.join("config.json"), config.to_string()).unwrap();
    failure(
        pipe(
            command(root).args(["config.json", "--inspect", "src/Read.txt"]),
            MODEL,
        ),
        "inspection requires a bundled target",
    );
    assert!(!root.join("src").exists());
}

#[test]
fn settings_follow_project_root_and_explicit_output_follows_cwd() {
    let tmp = tempdir().unwrap();
    let project = tmp.path();
    let cwd = project.join("work");
    fs::create_dir(&cwd).unwrap();
    let config = settings("src");
    fs::write(project.join("client settings.json"), config.to_string()).unwrap();
    let model = serde_json::from_str(MODEL).unwrap();
    let expected = smithplates::generate(&model, &config, project)
        .unwrap()
        .artifacts;
    assert!(!expected.is_empty());
    let mut cmd = command(&cwd);
    cmd.env("SMITHY_ROOT_DIR", project).args([
        "--settings",
        "client settings.json",
        "--output",
        "out/generated",
    ]);
    success(pipe(&mut cmd, MODEL));
    let path = cwd.join("out/generated");
    assert_eq!(files(&path), expected);
    assert!(!project.join("out").exists());
    let first = path.join(expected.keys().next().unwrap());
    fs::write(&first, "old").unwrap();
    fs::hard_link(&first, cwd.join("unrelated")).unwrap();
    fs::write(path.join("keep"), "keep").unwrap();
    success(pipe(&mut cmd, MODEL));
    assert_eq!(fs::read(cwd.join("unrelated")).unwrap(), b"old");
    let mut actual = files(&path);
    assert_eq!(actual.remove(Path::new("keep")).unwrap(), b"keep");
    assert_eq!(actual, expected);
}

#[test]
fn relative_plugin_directory_is_resolved_once_per_alias() {
    let tmp = tempdir().unwrap();
    let project = tmp.path();
    let model: Value = serde_json::from_str(MODEL).unwrap();
    for name in ["one", "two"] {
        let config = settings(name);
        let path = Path::new("build/public").join(name);
        let cwd = project.join(&path);
        fs::create_dir_all(&cwd).unwrap();
        let filename = format!("{name}.json");
        fs::write(project.join(&filename), config.to_string()).unwrap();
        success(pipe(
            command(&cwd)
                .env("SMITHY_ROOT_DIR", project)
                .env("SMITHY_PLUGIN_DIR", &path)
                .arg(filename),
            MODEL,
        ));
        let expected = smithplates::generate(&model, &config, project).unwrap();
        assert!(!expected.artifacts.is_empty());
        assert_eq!(files(&cwd), expected.artifacts);
        assert!(!cwd.join("build").exists());
    }
}

#[test]
fn diff_validates_before_publication_and_accepts_a_documented_final_drop() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let config = json!({"python":{"SQL":{
        "sqlite":{"enable":true,"migrationLocation":"schema"},
        "migrationDiff":{"baseline":"old.json","version":2,"outputDirectory":"changes"},
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    fs::write(root.join("settings.json"), config.to_string()).unwrap();
    let old = json!({"smithy":"2.0","shapes":{"app#Item":{
        "type":"structure", "traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},
        "members":{"id":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}}}
    }}});
    fs::write(root.join("old.json"), old.to_string()).unwrap();
    let mut cmd = command(root);
    cmd.args(["--settings", "settings.json", "--output", "stage"]);
    let mut current = json!({"smithy":"2.0","shapes":{}});
    failure(pipe(&mut cmd, &current.to_string()), "@sqlManualMigration");
    current["shapes"]["app#Retire"] = json!({"type":"structure","traits":{
        "smithplates.codegen.sql#sqlManualMigration":{
            "version":2,"tables":["app#Item"],"sqlite":{"performed":"Dropped items."}
        }
    }});
    success(pipe(&mut cmd, &current.to_string()));
    assert!(!root.join("stage").exists());
}

#[test]
fn rejects_bad_invocations_and_empty_selections_before_publication() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    failure(pipe(&mut command(root), ""), "usage:");
    failure(pipe(command(root).arg("--settings"), ""), "--settings");
    failure(pipe(command(root).arg("--unknown"), ""), "--unknown");
    let mut cmd = command(root);
    cmd.args(["--settings", "config.json", "--output", "out"]);
    failure(pipe(&mut cmd, ""), "config.json");
    let config = root.join("config.json");
    for invalid in ["{", "[]", r#"{"plugins":{"smithplates":{}}}"#] {
        fs::write(&config, invalid).unwrap();
        failure(pipe(&mut cmd, ""), "config.json");
    }
    fs::write(&config, settings("src").to_string()).unwrap();
    for invalid in ["", "[", "{}", "null", r#"{"smithy":"2.0","shapes":{}} {}"#] {
        failure(pipe(&mut cmd, invalid), "stdin");
    }
    let empty = pipe(&mut cmd, r#"{"smithy":"2.0","shapes":{}}"#);
    assert!(String::from_utf8_lossy(&empty.stderr).contains("warning:"));
    failure(empty, "No files generated");
    fs::write(&config, r#"{"unknown":{}}"#).unwrap();
    failure(pipe(&mut cmd, MODEL), "unknown");
    assert!(!root.join("out").exists());
}

#[test]
fn unsafe_output_settings_cannot_escape() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let outside = root.join("outside");
    for source in [
        "../outside",
        "src/../../outside",
        outside.to_str().unwrap(),
        r"..\outside",
        r"C:\outside",
    ] {
        fs::write(root.join("config.json"), settings(source).to_string()).unwrap();
        failure(
            pipe(
                command(root).args(["config.json", "--output", "out"]),
                MODEL,
            ),
            "unsafe",
        );
        assert!(!outside.exists() && !root.join("out").exists(), "{source}");
    }
}

#[test]
fn openapi_preserves_node_values_and_member_order_and_reports_failed_writes() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let input = MODEL.replace(
        "\"shapes\":",
        r#""metadata":{"x":12345678901234567890.123456789},"shapes":"#,
    );
    let mut cmd = command(root);
    cmd.args(["--openapi", "--output", "stage"]);
    success(pipe(&mut cmd, &input));
    let path = root.join("stage/model.json");
    let actual = fs::read_to_string(&path).unwrap();
    assert!(actual.contains("12345678901234567890.123456789"));
    assert!(actual.find("\"title\"").unwrap() < actual.find("\"count\"").unwrap());
    let ast: Value = serde_json::from_str(&actual).unwrap();
    assert_eq!(
        ast["shapes"]["catalog#Catalog"]["traits"],
        json!({"aws.protocols#restJson1":{}})
    );
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    failure(pipe(&mut cmd, MODEL), "model.json");
    assert!(files(&root.join("stage")).is_empty());
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_in_settings_output_ancestors_and_artifacts() {
    use std::os::unix::fs::symlink;
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let outside = root.join("outside");
    let out = root.join("out");
    fs::create_dir(&outside).unwrap();
    fs::write(root.join("config.json"), settings("src").to_string()).unwrap();
    symlink(root.join("config.json"), root.join("link.json")).unwrap();
    failure(pipe(command(root).arg("link.json"), ""), "symbolic link");
    symlink(&outside, &out).unwrap();
    for path in ["out", "out/nested"] {
        failure(
            pipe(command(root).args(["--openapi", "--output", path]), MODEL),
            "symbolic link",
        );
    }
    fs::remove_file(&out).unwrap();
    fs::create_dir(&out).unwrap();
    symlink(&outside, out.join("src")).unwrap();
    failure(
        pipe(
            command(root).args(["config.json", "--output", "out"]),
            MODEL,
        ),
        "symbolic link",
    );
    fs::remove_file(out.join("src")).unwrap();
    symlink(outside.join("absent"), out.join("model.json")).unwrap();
    failure(
        pipe(command(root).args(["--openapi", "--output", "out"]), MODEL),
        "symbolic link",
    );
    assert!(out.join("model.json").is_symlink());
    assert!(files(&outside).is_empty());
    assert_eq!(fs::read_dir(out).unwrap().count(), 1);
}

#[test]
#[ignore = "requires Java Smithy CLI 1.71.0 (set SMITHY_BIN or put smithy on PATH)"]
fn java_run_aliases_match_standalone_and_in_process_for_each_projection() {
    let project = tempdir().unwrap();
    let root = project.path();
    let traits = Path::new(env!("CARGO_MANIFEST_DIR")).join("../traits/models");
    fs::write(
        root.join("catalog.smithy"),
        r#"$version: "2.0"
namespace catalog
use smithplates.codegen.http#httpService
@httpService service Catalog { version: "1", operations: [Read, Inspect] }
@readonly @tags(["items"]) @http(method: "GET", uri: "/items", code: 200)
operation Read { output: Item }
structure Item { @required name: String }
@readonly @tags(["private"]) @http(method: "GET", uri: "/inventory", code: 200)
operation Inspect { output: Inventory }
structure Inventory { @required count: Integer }
"#,
    )
    .unwrap();
    for name in ["one", "two"] {
        fs::write(
            root.join(format!("{name}.json")),
            settings(name).to_string(),
        )
        .unwrap();
    }
    let build = json!({
        "version":"1.0", "sources":["catalog.smithy"], "imports":[traits],
        "projections":{"public":{"transforms":[{"name":"excludeShapesByTag","args":{"tags":["private"]}}]}},
        "plugins":{
            "model":{},
            "run::first":{"command":[BIN, "--settings", "one.json"]},
            "run::second":{"command":[BIN, "two.json"], "sendPrelude":true}
        }
    });
    fs::write(root.join("smithy-build.json"), build.to_string()).unwrap();
    let smithy = std::env::var_os("SMITHY_BIN").unwrap_or_else(|| "smithy".into());
    success(
        Command::new(smithy)
            .current_dir(root)
            .args(["build", "--output", "build"])
            .output()
            .unwrap(),
    );
    for projection in ["source", "public"] {
        let dir = root.join("build").join(projection);
        let input = fs::read_to_string(dir.join("model/model.json")).unwrap();
        let ast: Value = serde_json::from_str(&input).unwrap();
        assert_eq!(
            ast["shapes"].get("catalog#Inspect").is_some(),
            projection == "source"
        );
        for (alias, name) in [("first", "one"), ("second", "two")] {
            let expected = smithplates::generate(&ast, &settings(name), root)
                .unwrap()
                .artifacts;
            assert!(!expected.is_empty());
            assert_eq!(files(&dir.join(alias)), expected);
            let output = root.join("direct").join(projection).join(alias);
            success(pipe(
                command(root)
                    .arg("--settings")
                    .arg(format!("{name}.json"))
                    .arg("--output")
                    .arg(&output),
                &input,
            ));
            assert_eq!(files(&output), expected);
        }
    }
    assert_ne!(
        files(&root.join("build/public/first")),
        files(&root.join("build/source/first"))
    );
}

#[test]
#[ignore = "requires Java Smithy CLI 1.71.0 and uv"]
fn java_query_timestamps_reach_httpx() {
    let project = tempdir().unwrap();
    let root = project.path();
    let generator = Path::new(env!("CARGO_MANIFEST_DIR"));
    let smithy = std::env::var_os("SMITHY_BIN").unwrap_or_else(|| "smithy".into());
    let model = Command::new(smithy)
        .current_dir(root)
        .args(["ast", "--no-config"])
        .arg(generator.join("../traits/models"))
        .arg(generator.join("tests/query_timestamps.smithy"))
        .arg(generator.join("tests/paths.smithy"))
        .arg(generator.join("tests/path_details.smithy"))
        .arg(generator.join("tests/module_names.smithy"))
        .arg(generator.join("tests/module_query.smithy"))
        .output()
        .unwrap();
    assert!(model.status.success(), "{model:?}");
    for library in ["httpx", "httpx2"] {
        let mut settings = json!({"python":{"http":{
            "client":{"mode":"both","httpLibrary":library},
            "outputs":[{"services":["Calendar","Choices","Files","Search"],"sourceOutputDir":"src/generated","testOutputDir":"tests"}]
        }}});
        let generate = |settings: &Value, output: &str| {
            fs::write(root.join("settings.json"), settings.to_string()).unwrap();
            success(pipe(
                command(root).args(["--settings", "settings.json", "--output", output]),
                std::str::from_utf8(&model.stdout).unwrap(),
            ));
            root.join(output).join("src")
        };
        let src = generate(&settings, library);
        // Filtering out Archive must not free its filename for paths#__path__.
        assert!(!src.join("generated/paths/model__path__.py").exists());
        assert!(src.join("generated/paths/model__path___.py").is_file());
        assert!(!src.join("generated/paths/__path__.py").exists());
        fs::write(
            src.join("response_types.py"),
            format!(
                r#"from collections.abc import AsyncIterator, Iterator
from typing import assert_type
from {library} import Response
from generated.events.__empty__ import __empty__ as Empty
from generated.events.busy import Busy
from generated.events.bytes import bytes as BytesModel
from generated.events.calendar.client import client_response as bindings
from generated.events.calendar.client.events_client import EventsApiClient as AsyncEvents
from generated.events.calendar.client.events_sync_client import EventsApiClient as SyncEvents
from generated.events.client_response_error import ClientResponseError as ErrorModel
from generated.events.dataclass import dataclass as Metadata
from generated.events.headers_output import HeadersOutput
from generated.events.id import id_ as Color
from generated.events.item_binding import ItemBinding
from generated.events.missing import Missing
from generated.events.summary_output import SummaryOutput
from generated.filters.__file__ import Model__file___ as Status
from generated.filters.find_output import FindOutput
from generated.filters.search.client.files_client import FilesApiClient as Search
from generated.filters.search.client.files_sync_client import FilesApiClient as SyncSearch
from generated.sample.__file__ import Model__file___ as File
from generated.sample.__name__ import Model__name__ as Name
from generated.sample.choices.client import client_response as choices
from generated.sample.files.client import client_response as files
from generated.sample.files.client.files_client import FilesApiClient
from generated.sample.files.client.files_sync_client import FilesApiClient as SyncFiles
from generated.sample.files.client.metadata_client import MetadataApiClient
from generated.sample.files.client.metadata_sync_client import MetadataApiClient as SyncMetadata
from generated.sample.id import id_ as Choice
from generated.sample.model__file__ import Model__file__

def check(response: Response) -> None:
    assert_type(files.read_binding.parse(response), File)
    assert_type(files.get_name_binding.parse(response), Name)
    assert_type(bindings.__summary___binding__.parse(response), ErrorModel)
    assert_type(bindings.get_empty_binding.parse(response), Empty | None)
    assert_type(bindings.read_empty_binding.parse(response), Empty)
    assert_type(bindings.get_metadata_binding.parse(response), Metadata)
    assert_type(choices.get_choice_binding.parse(response), Choice)
    assert_type(bindings.summary_binding.parse(response), SummaryOutput)
    assert_type(bindings.filter_items_binding.parse(response), SummaryOutput)
    assert_type(bindings.search_binding.parse(response), None)
    assert_type(bindings.validate_item_binding.parse(response), ItemBinding | Missing | None)
    assert_type(bindings.find_item_binding.parse(response), ItemBinding | Missing | None)
    assert_type(bindings.get_color_binding.parse(response), Color)
    assert_type(bindings.read_bytes_binding.parse(response), BytesModel)
    assert_type(bindings.headers_binding.parse(response), HeadersOutput | Missing | Busy)
    assert_type(bindings.file_binding.parse(response), bytes | Missing | Busy)
    assert_type(bindings.download_binding.parse(response), Missing | Busy)

async def check_models(
    read: FilesApiClient, sync_read: SyncFiles, metadata: MetadataApiClient,
    sync_metadata: SyncMetadata, search: Search, sync_search: SyncSearch,
) -> None:
    file = assert_type(await read.read(), File)
    assert_type(file.other, Model__file__ | None)
    assert_type(sync_read.read(), File)
    assert_type(await metadata.get_name(), Name)
    assert_type(sync_metadata.get_name(), Name)
    assert_type(await search.find(Status.OPEN), FindOutput)
    assert_type(sync_search.find(Status.OPEN), FindOutput)

async def check_bytes(sync: SyncEvents, events: AsyncEvents) -> None:
    assert_type(sync.read_bytes(), BytesModel)
    assert_type(await events.read_bytes(), BytesModel)
    assert_type(sync.file(), bytes | Missing | Busy)
    assert_type(await events.file(), bytes | Missing | Busy)
    with sync.download() as chunks:
        assert_type(chunks, Iterator[bytes] | Missing | Busy)
    async with events.download() as stream:
        assert_type(stream, AsyncIterator[bytes] | Missing | Busy)
"#
            ),
        )
        .unwrap();
        let harness = generator.join("../../language-test-harnesses/python");
        let uv = |src: &Path| {
            let mut cmd = Command::new("uv");
            cmd.current_dir(src)
                .args(["run", "--locked", "--project"])
                .arg(&harness)
                .env("UV_PROJECT_ENVIRONMENT", root.join("venv"))
                .env_remove("MYPYPATH")
                .env("PYTHONPATH", src)
                .env("PYTHONOPTIMIZE", "0");
            cmd
        };
        success(
            uv(&src)
                .args(["mypy", "--explicit-package-bases", "--config-file"])
                .arg(harness.join("pyproject.toml"))
                .args(["generated", "response_types.py"])
                .output()
                .unwrap(),
        );
        success(
            uv(&src)
                .arg("python")
                .arg(generator.join("tests/query_timestamps.py"))
                .arg(library)
                .output()
                .unwrap(),
        );

        // Only Files reaches Model__file__, which also reserves that class for Search.
        settings["python"]["http"]["outputs"][0]["services"] = json!(["Search"]);
        let filtered = generate(&settings, &format!("{library}-filtered"));
        assert!(!filtered.join("generated/sample").exists());
        assert_eq!(
            files(&filtered.join("generated/filters")),
            files(&src.join("generated/filters"))
        );

        settings["python"]["http"]["server"] = json!({});
        settings["python"]["http"]["outputs"][0]["services"] = json!(["Files", "Search"]);
        let combined = generate(&settings, &format!("{library}-combined"));
        success(
            uv(&combined)
                .arg("python")
                .arg(generator.join("tests/module_names.py"))
                .arg(library)
                .output()
                .unwrap(),
        );

        settings["python"]["http"]["outputs"][0]["services"] = json!(["Archive"]);
        let archive = generate(&settings, &format!("{library}-archive"));
        assert!(!archive.join("generated/paths/__path__.py").exists());
        for order in ["parent-first", "nested-first"] {
            success(
                uv(&archive)
                    .arg("python")
                    .arg(generator.join("tests/paths.py"))
                    .args([library, order])
                    .output()
                    .unwrap(),
            );
        }
    }
}

#[test]
#[ignore = "requires Java Smithy CLI 1.71.0 (set SMITHY_BIN or put smithy on PATH)"]
fn java_and_native_recheck_external_overrides() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let views = root.join("my views");
    fs::create_dir(&views).unwrap();
    let traits = Path::new(env!("CARGO_MANIFEST_DIR")).join("../traits/models");
    let build = json!({"version":"1.0","sources":["model.json"],"imports":[traits],
        "plugins":{"model":{},"run::api":{"command":[BIN,"--settings","views.json"]}}});
    fs::write(root.join("smithy-build.json"), build.to_string()).unwrap();
    fs::write(root.join("model.json"), MODEL).unwrap();
    let mut config = settings("src");
    config["typescript"]["enableExternalTemplates"] = true.into();
    config["typescript"]["http"]["client"]["additionalTemplatesDirectory"] = "my views".into();
    fs::write(root.join("views.json"), config.to_string()).unwrap();
    fs::write(
        views.join("outputs.json"),
        json!({"shared":[{
            "id":"custom.index","overrides":"typescript.http.client.clients_index",
            "artifactKind":"src","template":"index.txt","binding":{"type":"service"},
            "outputPath":"{{smithyNamespaceDir}}/{{serviceModuleName}}/clients/index.ts"
        }]})
        .to_string(),
    )
    .unwrap();
    fs::write(views.join("index.txt"), "// {% include \"label.txt\" %}").unwrap();
    let fragment = views.join("label.txt");
    let host = smithplates::Generator::new(&config, root).unwrap();
    let smithy = std::env::var_os("SMITHY_BIN").unwrap_or_else(|| "smithy".into());
    let run = |dir: &str| {
        Command::new(&smithy)
            .current_dir(root)
            .args(["build", "--output", dir])
            .output()
            .unwrap()
    };
    let mut original = None;
    for (dir, text, expected) in [
        ("first", "API {{ service.name }}", "// API Catalog"),
        ("again", "API {{ service.name }}", "// API Catalog"),
        ("edit", "SDK {{ service.name }}", "// SDK Catalog"),
        ("broken", "{% if false %}{{ class(true) }}{% endif %}", ""),
        ("fixed", "API {{ service.name }}", "// API Catalog"),
    ] {
        if dir != "again" {
            fs::write(&fragment, text).unwrap()
        }
        let result = run(dir);
        let source = root.join(dir).join("source");
        let tree = source.join("api");
        if dir == "broken" {
            assert!(!result.status.success());
            let native = host
                .generate(&serde_json::from_str(MODEL).unwrap())
                .unwrap_err();
            let log = format!(
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            for phrase in ["label.txt:1:", "expected Text", "Bool"] {
                assert!(native.message.contains(phrase), "{native}");
                assert!(log.contains(phrase), "{log}");
            }
            assert!(!tree.exists() || files(&tree).is_empty());
            continue;
        }
        success(result);
        let projection =
            serde_json::from_slice(&fs::read(source.join("model/model.json")).unwrap()).unwrap();
        let generated = host.generate(&projection).unwrap().artifacts;
        assert_eq!(files(&tree), generated);
        assert_eq!(
            generated[Path::new("src/catalog/catalog/clients/index.ts")],
            expected.as_bytes()
        );
        if dir == "first" {
            original = Some(generated)
        } else if dir != "edit" {
            assert_eq!(original.as_ref(), Some(&generated))
        }
    }
}
