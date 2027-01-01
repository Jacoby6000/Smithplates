use serde_json::{Value, json};
use smithplates::{Generation, generate};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn model() -> Value {
    json!({"smithy":"2.0","shapes":{
        "sample#Inventory":{"type":"service","version":"2026-01-01","traits":{"smithplates.codegen.http#httpService":{}},"operations":[{"target":"sample#FindItem"}]},
        "sample#FindItem":{"type":"operation","traits":{"smithy.api#tags":["items"],"smithy.api#http":{"method":"GET","uri":"/items","code":200}},"output":{"target":"shared#Item"}},
        "shared#Item":{"type":"structure","members":{"text":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}}}
    }})
}

fn config() -> Value {
    json!({"python":{"enableExternalTemplates":true,"http":{
        "server":{"templateDirectory":"views"},
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}})
}

fn copy_pages(root: &Path, groups: &[&str]) -> PathBuf {
    let sources = root.join("pages");
    for group in groups {
        let dest = sources.join(group);
        fs::create_dir_all(&dest).unwrap();
        for entry in fs::read_dir(Path::new("templates").join(group)).unwrap() {
            let file = entry.unwrap();
            if file.path().is_file() {
                fs::copy(file.path(), dest.join(file.file_name())).unwrap();
            }
        }
    }
    sources
}

#[test]
fn python_pages_use_checked_sources_and_recover_after_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let mut settings = config();
    let python = &mut settings["python"];
    python["http"]["server"] = json!({"webFramework":"fastapi"});
    let expected = generate(&model(), &settings, tmp.path()).unwrap();
    let sources = copy_pages(tmp.path(), &["fastapi", "py_models", "py_bindings"]);
    settings["python"]["templateSourcesDirectory"] = "pages".into();
    let generator = smithplates::Generator::new(&settings, tmp.path()).unwrap();
    let run = || generator.generate(&model());
    assert_eq!(run().unwrap(), expected);
    let page = sources.join("py_models/structure.py");
    let src = fs::read_to_string(&page).unwrap();
    fs::write(&page, "# {{ class }}\n").unwrap();
    assert!(run().unwrap().artifacts.values().any(|s| s == b"# Item"));
    fs::write(&page, "{% if false %}{{ typo }}{% endif %}").unwrap();
    let error = run().unwrap_err().message;
    assert!(
        error.contains("structure.py:1:") && error.contains("typo"),
        "{error}"
    );
    fs::write(&page, "{% if false %}{{ *true }}{% endif %}").unwrap();
    assert!(
        run()
            .unwrap_err()
            .message
            .contains("unsupported expression")
    );
    fs::write(&page, src).unwrap();
    let include = sources.join("fastapi/operation.py");
    let fragment = fs::read_to_string(&include).unwrap();
    fs::write(&include, "{% if false %}{{ fw.get(true) }}{% endif %}").unwrap();
    let error = run().unwrap_err().message;
    assert!(
        error.contains("operation.py:1:") && error.contains("expected Text"),
        "{error}"
    );
    fs::remove_file(&include).unwrap();
    assert!(run().unwrap_err().message.contains("operation.py"));
    fs::write(&include, fragment).unwrap();
    assert_eq!(run().unwrap(), expected);
    settings["python"]["enableExternalTemplates"] = false.into();
    assert_eq!(
        generate(&model(), &settings, tmp.path()).unwrap_err().stage,
        "settings"
    );
}

fn check_client_sources(language: &str, library: &str, groups: &[&str], files: &[&str]) {
    let tmp = tempfile::tempdir().unwrap();
    let sources = copy_pages(tmp.path(), groups);
    let mut input = model();
    let operation = &mut input["shapes"]["sample#FindItem"];
    operation["input"] = json!({"target":"sample#FindItemInput"});
    operation["traits"]["smithy.api#http"]["uri"] = "/items/{id}".into();
    input["shapes"]["sample#FindItemInput"] = json!({"type":"structure","members":{
        "id":{"target":"smithy.api#String","traits":{"smithy.api#required":{},"smithy.api#httpLabel":{}}}
    }});
    let mut secured = input.clone();
    secured["shapes"]["sample#Inventory"]["traits"]["smithy.api#httpBearerAuth"] = json!({});
    let mut settings = json!({(language):{"http":{
        "client":{"httpLibrary":library},
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    let expected = generate(&input, &settings, tmp.path()).unwrap();
    let protected = generate(&secured, &settings, tmp.path()).unwrap();
    settings[language]["templateSourcesDirectory"] = "pages".into();
    assert_eq!(
        generate(&input, &settings, tmp.path()).unwrap_err().stage,
        "settings"
    );
    settings[language]["enableExternalTemplates"] = true.into();
    let generator = smithplates::Generator::new(&settings, tmp.path()).unwrap();
    for file in files {
        assert_eq!(generator.generate(&input).unwrap(), expected);
        assert_eq!(generator.generate(&secured).unwrap(), protected);
        let path = sources.join(file);
        let original = fs::read_to_string(&path).unwrap();
        let marker = if file.ends_with("model_validation.ts") {
            "// test edit"
        } else {
            r#"// {{ "test edit" }}"#
        };
        fs::write(&path, format!("{marker}\n{original}")).unwrap();
        let result = generator.generate(&input).unwrap();
        let edited = |bytes: &Vec<u8>| String::from_utf8_lossy(bytes).contains("// test edit");
        assert!(result.artifacts.values().any(edited), "{file}");
        if *file == "ts_models/index.ts" {
            // This file is both a standalone index and the shared model header.
            for suffix in ["sample/index.ts", "shared/item.ts"] {
                assert!(
                    result
                        .artifacts
                        .iter()
                        .any(|(path, bytes)| path.ends_with(suffix) && edited(bytes)),
                    "{suffix}"
                );
            }
        }
        let error = generator.generate(&secured).unwrap_err().message;
        assert!(
            error.contains(file) && error.contains("unmodified bundled HTTP"),
            "{error}"
        );
        let invalid = "{% if false %}{{ unknown_field }}{% endif %}";
        fs::write(&path, invalid).unwrap();
        if file.ends_with("model_validation.ts") {
            let output = generator.generate(&input).unwrap();
            assert!(
                output
                    .artifacts
                    .values()
                    .any(|bytes| bytes == invalid.as_bytes())
            );
        } else {
            let error = generator
                .generate_into(&input, |_| -> Result<(), String> {
                    panic!("published invalid template {file}")
                })
                .unwrap_err()
                .message;
            assert!(
                error.contains(file) && error.contains("unknown_field"),
                "{error}"
            );
        }
        fs::remove_file(&path).unwrap();
        assert!(
            generator
                .generate(&input)
                .unwrap_err()
                .message
                .contains(file)
        );
        fs::write(path, original).unwrap();
    }
    assert_eq!(generator.generate(&input).unwrap(), expected);
}

#[test]
fn typescript_pages_includes_and_helpers_reload_and_protect_authentication() {
    check_client_sources(
        "typescript",
        "fetch",
        &["ts_client", "ts_models"],
        &[
            "ts_models/index.ts",
            "ts_models/structure.ts",
            "ts_client/registry.ts",
            "ts_client/encode.ts",
            "ts_client/model_validation.ts",
        ],
    );
}

fn sql_and_http_model() -> Value {
    let mut input = model();
    input["shapes"]["sample#FindItem"]["input"] = json!({"target":"smithy.api#Unit"});
    let traits = &mut input["shapes"]["sample#Inventory"]["traits"];
    traits["smithplates.codegen.sql#sqlService"] = json!({});
    traits["smithy.api#httpBearerAuth"] = json!({});
    input
}

#[test]
fn aggregate_strategy_constructors_keep_their_signatures() {
    use smithplates::{Strategy, strategy};

    let root = Path::new(".");
    let plain: strategy::Strategy =
        Strategy::configured("python", &config()["python"], root).unwrap();
    assert_eq!(plain.file("__path__"), "__path__.py");
    let mut input = model();
    input["shapes"]["sample#__path__"] = json!({"type":"structure"});
    let checked: Strategy = strategy::Strategy::python_http(&input).unwrap();
    assert_eq!(checked.file("__path__"), "model__path__.py");
    let base = strategy::base_config("python/base_config.json").unwrap();
    let parsed: Strategy = serde_json::from_slice(base).unwrap();
    assert_eq!(parsed.file("Item"), plain.file("Item"));
    let member: fn(&Strategy, &str) -> String = Strategy::member;
    assert_eq!(member(&parsed, "Item"), plain.member("Item"));
    let prefix: String = parsed.comment_prefix;
    assert_eq!(prefix, plain.comment_prefix);
    let from_json = Strategy::from_json(std::str::from_utf8(base).unwrap()).unwrap();
    assert_eq!(
        from_json.member("Item"),
        Strategy::new("python").unwrap().member("Item")
    );
}

#[test]
fn aggregate_view_borrows_the_public_strategy() {
    use smithplates::{Strategy, View};

    let input = model();
    let settings = config();
    let strategy = Strategy::new("python").unwrap();
    let view = View {
        model: &input,
        language: "python",
        settings: &settings["python"],
        output: &settings["python"]["http"]["outputs"][0],
        service: "sample#Inventory",
        operations: &[],
        models: &[],
        subject: None,
        tag: None,
        role: "server",
        variant: "fastapi",
        template: "example.txt",
        id: "example",
        package: "sample",
        strategy: &strategy,
        root: Path::new("."),
    };
    let borrowed: &Strategy = view.strategy;
    assert!(std::ptr::eq(borrowed, &strategy));
    assert_eq!(view.shape(view.service)["type"], "service");
}

#[test]
fn telemetry_decks_share_one_helper_and_reject_conflicting_content() {
    use smithplates::providers::Composition;

    let input = sql_and_http_model();
    let outputs = json!([{"sourceOutputDir":"src","testOutputDir":"tests"}]);
    let mut settings = json!({"python":{
        "openTelemetry":{"enabled":true},
        "sql":{"outputs":outputs,"sqlite":{"enable":true,"migrationLocation":"db"}},
        "http":{"client":{},"outputs":outputs}
    }});
    let root = Path::new(".");
    let combined = generate(&input, &settings, root).unwrap();
    let helper = Path::new("src/smithplates/codegen/_otel.py");
    for (feature, name) in [("http", "_otel_http.py"), ("sql", "_otel_db.py")] {
        let single = json!({"python":{
            "openTelemetry":{"enabled":true}, (feature):settings["python"][feature]
        }});
        let output = generate(&input, &single, root).unwrap();
        assert_eq!(output.artifacts[helper], combined.artifacts[helper]);
        let path = helper.with_file_name(name);
        assert_eq!(output.artifacts[&path], combined.artifacts[&path]);
    }
    settings["providers"] = json!({"extra":{"output":"src","settings":{}}});
    let composition = Composition::new(&settings, root).unwrap();
    let merge = |bytes: &[u8]| {
        composition.generate(&input, |_| {
            Ok(vec![(
                "smithplates/codegen/_otel.py".into(),
                bytes.to_vec(),
            )])
        })
    };
    assert_eq!(merge(&combined.artifacts[helper]).unwrap(), combined);
    assert_eq!(
        merge(b"changed").unwrap_err(),
        "generation: path collision: src/smithplates/codegen/_otel.py has different content"
    );
}

#[test]
fn explicit_telemetry_classpath_resolves_during_inspection_and_generation() {
    let settings = json!({"python":{"http":{
        "client":{"httpLibrary":"httpx2","additionalTemplatesDirectory":"classpath:python/src/telemetry"},
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    let generator = smithplates::Generator::new(&settings, ".").unwrap();
    let input = model();
    let generated = generator.generate(&input).unwrap();
    let path = "src/shared/item.py";
    assert!(generated.artifacts.contains_key(Path::new(path)));
    assert!(
        !generator
            .inspect(&input, path)
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
    let helper = Path::new("src/smithplates/codegen/_otel.py");
    assert_eq!(
        generated.artifacts[helper],
        include_bytes!("../../../templates/python/src/http/telemetry/_otel.py")
    );
}

#[test]
fn python_http_escapes_path_modules_with_a_model_package_override() {
    let mut input = sql_and_http_model();
    input["shapes"]["sample#__path__"] = json!({"type":"enum","members":{
        "OPEN":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"open"}}
    }});
    input["shapes"]["shared#Item"]["members"]["status"] = json!({"target":"sample#__path__"});
    let settings = json!({"python":{
        "sql":{"outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]},
        "http":{"client":{},"modelsPackageName":"domain.types",
            "outputs":[{"sourceOutputDir":"http","testOutputDir":"http_tests"}]}
    }});
    let files = generate(&input, &settings, Path::new("."))
        .unwrap()
        .artifacts;
    assert!(files.contains_key(Path::new("sql/sample/__path__.py")));
    assert!(files.contains_key(Path::new("http/sample/model__path__.py")));
    let item = std::str::from_utf8(&files[Path::new("http/shared/item.py")]).unwrap();
    assert!(item.contains("from domain.types.model__path__ import __path__"));
}

#[test]
fn python_http_class_remapping_preserves_sql_output() {
    let mut input = sql_and_http_model();
    input["shapes"]["sample#__file__"] = json!({"type":"enum","members":{
        "OPEN":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"open"}}
    }});
    input["shapes"]["shared#Item"]["members"]["status"] = json!({"target":"sample#__file__"});
    let mut settings = json!({"python":{"sql":{
        "outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]
    }}});
    let run = |settings: &Value| {
        generate(&input, settings, Path::new("."))
            .unwrap()
            .artifacts
    };
    let sql = run(&settings);
    let source = |path: &str| std::str::from_utf8(&sql[Path::new(path)]).unwrap();
    assert!(source("sql/sample/__file__.py").contains("class __file__(StrEnum):"));
    assert!(source("sql/sample/models/inventory_models.py").contains(".__file__ import __file__"));

    settings["python"]["http"] = json!({
        "client":{},"outputs":[{"sourceOutputDir":"http","testOutputDir":"http_tests"}]
    });
    let mixed = run(&settings);
    for (path, bytes) in sql {
        assert_eq!(mixed[&path], bytes, "changed {}", path.display());
    }
    let model = &mixed[Path::new("http/sample/__file__.py")];
    assert!(
        std::str::from_utf8(model)
            .unwrap()
            .contains("class Model__file__(StrEnum):")
    );
}

fn rust_sql_models_config() -> Value {
    json!({"rust":{
        "enableExternalTemplates":true, "templateSourcesDirectory":"pages",
        "sql":{
            "templateDirectory":"classpath:rust/src/http/models",
            "outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]
        }
    }})
}

#[test]
fn rust_get_payloads_validate_models_selected_only_by_sql() {
    let mut input = model();
    input["shapes"]["sample#Inventory"]["traits"]["smithplates.codegen.sql#sqlService"] = json!({});
    input["shapes"]["shared#Item"]["members"]["text"] = json!({
        "target":"smithy.api#Document","traits":{"smithy.api#required":{},"smithy.api#httpPayload":{}}
    });
    let settings = json!({"rust":{
        "sql":{"templateDirectory":"classpath:rust/src/http/models",
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]},
        "http":{"client":{},"outputs":[{"sourceOutputDir":"src","targets":["client","runtime"]}]}
    }});
    let generator = smithplates::Generator::new(&settings, Path::new(".")).unwrap();
    let files = generator.generate(&input).unwrap().artifacts;
    assert_eq!(files.len(), 5);
    let path = "src/generated/models.rs";
    assert!(
        String::from_utf8_lossy(&files[Path::new(path)]).contains("pub text: serde_json::Value")
    );

    input["shapes"]["db#Status"] = json!({"type":"intEnum","members":{
        "ON":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":1}}
    }});
    input["shapes"]["db#User"] = json!({"type":"structure",
        "traits":{"smithplates.codegen.sql#sqlTable":{"name":"users"}},
        "members":{
            "id":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
            "status":{"target":"db#Status"}
        }
    });
    let contexts = generator.inspect(&input, path).unwrap();
    let values = &contexts[0]["values"];
    assert_eq!(values["role"], "sql");
    assert_eq!(values["models"].as_array().unwrap().len(), 3);
    let error = generator
        .generate_into(&input, |_| -> Result<(), String> {
            panic!("published invalid SQL models")
        })
        .unwrap_err();
    assert!(
        error.message.contains("db#Status: unsupported intEnum"),
        "{error}"
    );
}

#[test]
fn sql_can_append_the_shared_rust_runtime_with_or_without_a_dialect() {
    let mut input = model();
    input["shapes"]["sample#Inventory"]["traits"]["smithplates.codegen.sql#sqlService"] = json!({});
    let mut settings = json!({"rust":{"sql":{
        "templateDirectory":"classpath:rust/src/http/models",
        "additionalTemplatesDirectory":"classpath:rust/src/http/client",
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    let run = |s: &Value| generate(&input, s, Path::new(".")).unwrap().artifacts;
    let expected = run(&settings);
    assert_eq!(expected.len(), 4);
    for name in ["models.rs", "http_problem.rs", "mod.rs", "runtime.rs"] {
        assert!(expected.contains_key(&Path::new("src/generated").join(name)));
    }
    settings["rust"]["sql"]["sqlite"] = json!({"enable":true,"migrationLocation":"db"});
    assert_eq!(run(&settings), expected);
}

#[test]
fn rust_client_deck_checks_sql_selection_before_expansion() {
    let mut input = sql_and_http_model();
    input["shapes"]["sample#Other"] = input["shapes"]["sample#Inventory"].clone();
    let config = json!({"rust":{"sql":{
        "templateDirectory":"classpath:rust/src/http/client",
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    assert_eq!(
        generate(&input, &config, Path::new("."))
            .unwrap_err()
            .message,
        "bundled Rust client requires exactly one selected service per output"
    );
}

#[test]
fn sql_dialects_preserve_rust_http_models() {
    let tmp = tempfile::tempdir().unwrap();
    copy_pages(tmp.path(), &["reqwest"]);
    let input = sql_and_http_model();
    let models = Path::new("sql/generated/models.rs");
    let expected = generate(&input, &rust_sql_models_config(), tmp.path()).unwrap();
    for dialect in ["sqlite", "postgres"] {
        let mut settings = rust_sql_models_config();
        settings["rust"]["sql"][dialect] = json!({"enable":true,"migrationLocation":"db"});
        let output = generate(&input, &settings, tmp.path()).unwrap();
        assert_eq!(
            output.artifacts[models], expected.artifacts[models],
            "{dialect}"
        );
    }
}

fn reject_edited_rust_models(generator: &smithplates::Generator, input: &Value) {
    let error = generator
        .generate_into(input, |_| -> Result<(), String> {
            panic!("published modified models")
        })
        .unwrap_err()
        .message;
    assert!(
        error.contains("reqwest/models.rs.askama") && error.contains("unmodified bundled HTTP"),
        "{error}"
    );
}

#[test]
fn authenticated_http_protects_rust_models_rendered_by_sql() {
    let tmp = tempfile::tempdir().unwrap();
    let sources = copy_pages(tmp.path(), &["reqwest"]);
    let input = sql_and_http_model();
    let mut public = input.clone();
    public["shapes"]["sample#Inventory"]["traits"]
        .as_object_mut()
        .unwrap()
        .remove("smithy.api#httpBearerAuth");
    let mut settings = rust_sql_models_config();
    settings["rust"]["http"] = json!({
        "client":{"httpLibrary":"reqwest"},
        "outputs":[{"sourceOutputDir":"http","testOutputDir":"tests"}]
    });
    let page = sources.join("reqwest/models.rs.askama");
    let original = fs::read_to_string(&page).unwrap();
    for root in ["http", "sql"] {
        if root == "sql" {
            // Only the SQL deck supplies the models imported by this client.
            settings["rust"]["http"]["outputs"][0] = json!({"sourceOutputDir":"sql","testOutputDir":"tests","targets":["client","runtime"]});
        }
        let generator = smithplates::Generator::new(&settings, tmp.path()).unwrap();
        let output = generator.generate(&input).unwrap();
        let models = Path::new("sql/generated/models.rs");
        assert!(output.artifacts.contains_key(models));
        assert!(
            output
                .artifacts
                .contains_key(&Path::new(root).join("generated/models.rs"))
        );
        let client = &output.artifacts[&Path::new(root).join("generated/client.rs")];
        assert!(String::from_utf8_lossy(client).contains("super::models::Item"));
        fs::write(&page, format!("// edited\n{original}")).unwrap();
        reject_edited_rust_models(&generator, &input);
        assert!(generator.generate(&public).unwrap().artifacts[models].starts_with(b"// edited"));
        fs::write(&page, &original).unwrap();
    }
}

#[test]
fn sql_only_rust_models_use_resolved_operation_auth() {
    let tmp = tempfile::tempdir().unwrap();
    let page = copy_pages(tmp.path(), &["reqwest"]).join("reqwest/models.rs.askama");
    let mut input = sql_and_http_model();
    let generator = smithplates::Generator::new(&rust_sql_models_config(), tmp.path()).unwrap();
    let models = Path::new("sql/generated/models.rs");
    let output = generator.generate(&input).unwrap();
    assert!(output.artifacts.contains_key(models));
    fs::write(page, "// edited").unwrap();
    reject_edited_rust_models(&generator, &input);
    let mut optional = input.clone();
    optional["shapes"]["sample#FindItem"]["traits"]["smithy.api#optionalAuth"] = json!({});
    reject_edited_rust_models(&generator, &optional);

    input["shapes"]["sample#FindItem"]["traits"]["smithy.api#auth"] = json!([]);
    let output = generator.generate(&input).unwrap();
    assert_eq!(output.artifacts[models], b"// edited");
}

#[test]
fn sql_models_cached_for_a_public_service_cannot_bypass_auth() {
    let tmp = tempfile::tempdir().unwrap();
    let page = copy_pages(tmp.path(), &["reqwest"]).join("reqwest/models.rs.askama");
    let mut input = sql_and_http_model();
    input["shapes"]["sample#Public"] = input["shapes"]["sample#Inventory"].clone();
    input["shapes"]["sample#Public"]["traits"]["smithy.api#auth"] = json!([]);
    let public = json!({"services":["Public"],"sourceOutputDir":"public","testOutputDir":"tests"});
    let mut settings = rust_sql_models_config();
    settings["rust"]["sql"]["outputs"] = json!([public]);
    settings["rust"]["http"] = json!({"client":{"httpLibrary":"reqwest"},"outputs":[public]});
    fs::write(page, "// edited").unwrap();
    let output = generate(&input, &settings, tmp.path()).unwrap();
    let models = Path::new("public/generated/models.rs");
    assert_eq!(output.artifacts[models], b"// edited");

    settings["rust"]["sql"]["outputs"] = json!([
        public, {"services":["Inventory"],"sourceOutputDir":"sql","testOutputDir":"tests"}
    ]);
    let generator = smithplates::Generator::new(&settings, tmp.path()).unwrap();
    reject_edited_rust_models(&generator, &input);
}

#[test]
fn authenticated_http_allows_sql_edits_but_checks_http_includes() {
    let tmp = tempfile::tempdir().unwrap();
    let sources = copy_pages(
        tmp.path(),
        &["sql_models", "py_models", "py_bindings", "fastapi"],
    );
    let settings = json!({"python":{
        "enableExternalTemplates":true,"templateSourcesDirectory":"pages",
        "sql":{"outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]},
        "http":{"server":{},"outputs":[{"sourceOutputDir":"http","testOutputDir":"tests"}]}
    }});
    let page = sources.join("sql_models/models.py.askama");
    fs::write(&page, "# edited").unwrap();
    let run = || generate(&sql_and_http_model(), &settings, tmp.path());
    let models = Path::new("sql/sample/models/inventory_models.py");
    assert!(run().unwrap().artifacts[models].ends_with(b"# edited\n"));

    // No HTTP enum is selected. Only the SQL page reads this source.
    fs::write(sources.join("py_models/enum.py"), "# edited enum").unwrap();
    assert!(run().is_ok());
    fs::write(page, r#"{% include "py_models/enum.py" %}"#).unwrap();
    let error = run().unwrap_err().message;
    assert!(
        error.contains("py_models/enum.py") && error.contains("unmodified bundled HTTP"),
        "{error}"
    );
}

#[test]
fn rust_pages_reload_and_protect_authentication() {
    check_client_sources(
        "rust",
        "reqwest",
        &["reqwest"],
        &[
            "reqwest/client.rs.askama",
            "reqwest/models.rs.askama",
            "reqwest/headers.rs.askama",
            "reqwest/decode.rs.askama",
        ],
    );
}

#[test]
fn host_owns_manifest_and_recovers_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let invalid = smithplates::Generator::new(&json!({}), root);
    assert_eq!(invalid.err().unwrap().stage, "settings");
    let first = smithplates::Generator::new(&config(), root).unwrap();
    assert_eq!(
        first.generate(&json!({"smithy":"1.0"})).unwrap_err().stage,
        "model"
    );
    deck(root, json!([template()]));
    fs::write(root.join("views/api.txt"), "{{ service.name }}").unwrap();
    let rejected = first.generate_into(&model(), |_| Err::<(), _>("manifest is read-only"));
    assert_eq!(rejected.unwrap_err().stage, "output");
    let mut settings = config();
    settings["python"]["http"]["outputs"][0]["sourceOutputDir"] = "other".into();
    let second = smithplates::Generator::new(&settings, root).unwrap();
    let collect = |generation: Generation| {
        Ok::<_, String>(generation.artifacts.into_keys().collect::<Vec<_>>())
    };
    for (generator, base) in [(&first, "src"), (&second, "other"), (&first, "src")] {
        let manifest = generator.generate_into(&model(), collect).unwrap();
        assert_eq!(manifest, [Path::new(base).join("inventory/items.txt")]);
    }
}

#[test]
fn providers_validate_projections_and_combined_path_spellings() {
    let settings = json!({"providers":{"http":{"output":"extra","settings":{}}}});
    let generator = smithplates::providers::Composition::new(&settings, Path::new(".")).unwrap();
    let invalid = generator.generate(&Value::Null, |_| {
        panic!("invalid projection reached provider")
    });
    assert!(invalid.unwrap_err().contains("Smithy 2.0"));
    let result = generator.generate(&model(), |_| {
        Ok(vec![("Src/a".into(), vec![]), ("src/b".into(), vec![])])
    });
    assert!(result.unwrap_err().contains("path collision"));
    let result = generator.generate(&model(), |_| {
        Ok(vec![
            ("café/a".into(), vec![]),
            ("cafe\u{301}/b".into(), vec![]),
        ])
    });
    assert!(result.unwrap_err().contains("path collision"));
    let output = generator
        .generate(&model(), |_| {
            Ok(vec![("src/a".into(), vec![1]), ("src/a".into(), vec![1])])
        })
        .unwrap();
    assert_eq!(output.artifacts.len(), 1);
}

#[test]
fn sql_enum_cannot_shadow_an_explicit_provider_package() {
    let mut input = sql_and_http_model();
    input["shapes"]["sample#Status"] = json!({"type":"enum","members":{
        "OPEN":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"open"}}
    }});
    input["shapes"]["shared#Item"]["members"]["status"] = json!({"target":"sample#Status"});
    let settings = json!({
        "python":{"sql":{"outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}},
        "providers":{"extra":{"output":"src","settings":{}}}
    });
    let error = smithplates::providers::Composition::new(&settings, Path::new("."))
        .unwrap()
        .generate(&input, |_| {
            Ok(vec![("sample/status/__init__.py".into(), vec![])])
        })
        .unwrap_err();
    assert!(
        error.contains("status.py' shadows package 'src/sample/status'"),
        "{error}"
    );
}

#[test]
fn customer_language_uses_its_own_strategy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut settings = config();
    let mut item = template();
    item["outputPath"] = "{{serviceFileName}}".into();
    deck(root, json!([item]));
    fs::write(root.join("views/api.txt"), "{{ package }}").unwrap();
    let mut base: Value =
        serde_json::from_str(include_str!("../../../templates/python/base_config.json")).unwrap();
    base["namingStrategy"]["fileNames"]["suffix"] = ".custom".into();
    let file = root.join("views/base_config.json");
    fs::write(&file, base.to_string()).unwrap();
    settings["custom"] = settings.as_object_mut().unwrap().remove("python").unwrap();
    let out = generate(&model(), &settings, root).unwrap();
    assert_eq!(out.artifacts[Path::new("src/inventory.custom")], b"sample");
    for key in ["HTTP", "http"] {
        let legacy =
            json!({"providers":{"enableExternalTemplates":true,key:settings["custom"]["http"]}});
        let composition = smithplates::providers::Composition::new(&legacy, root).unwrap();
        assert_eq!(
            composition
                .generate(&model(), |_| panic!("expected a custom language"))
                .unwrap(),
            out
        );
    }
    let mut java = json!({"java":settings["custom"]});
    assert_eq!(generate(&model(), &java, root).unwrap(), out);
    let custom_java = json!({"Java":settings["custom"]});
    assert_eq!(generate(&model(), &custom_java, root).unwrap(), out);
    java["java"]["sql"] = json!({"outputs":[{"sourceOutputDir":"db","testOutputDir":"tests"}]});
    assert_eq!(generate(&model(), &java, root).unwrap(), out);
    base["typeSyntax"]["primitives"]["typo"] = "string".into();
    fs::write(file, base.to_string()).unwrap();
    assert!(generate(&model(), &settings, root).is_err());
    assert!(generate(&model(), &java, root).is_err());
}

fn deck(root: &Path, entries: Value) {
    fs::create_dir_all(root.join("views")).unwrap();
    fs::write(
        root.join("views/outputs.json"),
        json!({"shared":entries}).to_string(),
    )
    .unwrap();
}

fn template() -> Value {
    json!({"id":"api","artifactKind":"src","template":"api.txt","outputPath":"{{serviceModuleName}}/{{tagName}}.txt","binding":{"type":"operation","groupBy":"tag"}})
}

#[test]
fn rust_client_override_keeps_custom_naming_and_auth_checks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(
        root,
        json!([{
            "id":"custom", "overrides":"rust.http.client", "artifactKind":"src",
            "template":"api.txt", "outputPath":"client.rs", "binding":{"type":"service"}
        }]),
    );
    fs::write(root.join("views/api.txt"), "// {{ service.name }}").unwrap();
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["sample#New"] = shapes["sample#FindItem"].take();
    shapes.as_object_mut().unwrap().remove("sample#FindItem");
    shapes["sample#Inventory"]["operations"][0]["target"] = "sample#New".into();
    let settings = json!({"rust":{"enableExternalTemplates":true,"http":{
        "client":{"additionalTemplatesDirectory":"views"},
        "outputs":[{"sourceOutputDir":"src","targets":["client"]}]
    }}});
    let generator = smithplates::Generator::new(&settings, root).unwrap();
    let files = generator.generate(&input).unwrap().artifacts;
    assert_eq!(files.len(), 1);
    assert_eq!(files[Path::new("src/client.rs")], b"// Inventory");
    let info = generator.inspect(&input, "src/client.rs").unwrap();
    assert_eq!(info[0]["values"]["id"], "custom");
    input["shapes"]["sample#Inventory"]["traits"]["smithy.api#httpBearerAuth"] = json!({});
    let error = generator.generate(&input).unwrap_err();
    assert!(
        error.message.contains("authenticated REST operation"),
        "{error}"
    );
}

#[test]
fn custom_http_deck_renders_metadata_with_unhandled_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(root, json!([template()]));
    fs::write(root.join("views/api.txt"), "{{ service.name }}").unwrap();
    fs::write(
        root.join("views/base_config.json"),
        include_str!("../../../templates/python/base_config.json"),
    )
    .unwrap();
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["sample#Strings"] = json!({"type":"map",
        "key":{"target":"smithy.api#String"},"value":{"target":"smithy.api#String"}
    });
    shapes["sample#FindItem"]["input"] = json!({"target":"sample#Filters"});
    shapes["sample#Filters"] = json!({"type":"structure","members":{
        "query":{"target":"sample#Strings","traits":{"smithy.api#httpQueryParams":{}}},
        "headers":{"target":"sample#Strings","traits":{"smithy.api#httpPrefixHeaders":"X-Meta-"}}
    }});
    shapes["shared#Item"]["members"]["status"] =
        json!({"target":"smithy.api#Integer","traits":{"smithy.api#httpResponseCode":{}}});
    let settings = json!({"custom":config()["python"]});
    let output = generate(&input, &settings, root).unwrap();
    assert_eq!(
        output.artifacts[Path::new("src/inventory/items.txt")],
        b"Inventory"
    );
}

#[test]
fn sql_deck_respects_http_namespace_packages() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(
        root,
        json!([{
            "id":"python.http.models.init","artifactKind":"src","template":"api.txt",
            "outputPath":"{{smithyNamespaceDir}}/__init__.py","binding":{"type":"service"}
        }]),
    );
    fs::write(root.join("views/api.txt"), "# {{ service.name }}").unwrap();
    let mut settings = json!({"python":{
        "enableExternalTemplates":true,
        "sql":{"additionalTemplatesDirectory":"views","outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]},
        "http":{"client":{},"outputs":[{"sourceOutputDir":"http","testOutputDir":"tests"}]}
    }});
    for enabled in [false, true] {
        settings["python"]["http"]["namespacePackages"] = enabled.into();
        let output = generate(&sql_and_http_model(), &settings, root).unwrap();
        for path in ["sql/sample/__init__.py", "http/sample/__init__.py"] {
            assert_eq!(
                output.artifacts.contains_key(Path::new(path)),
                !enabled,
                "{path}"
            );
        }
    }
}

#[test]
fn mixed_case_sql_replacement_keeps_the_shared_namespace() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(
        root,
        json!([{
            "id":"report", "artifactKind":"src", "template":"api.txt",
            "outputPath":"{{rootNamespaceDir}}/report.txt", "binding":{"type":"service"}
        }]),
    );
    fs::write(root.join("views/api.txt"), "{{ service.name }}").unwrap();
    fs::write(
        root.join("views/base_config.json"),
        smithplates::strategy::base_config("python/base_config.json").unwrap(),
    )
    .unwrap();
    for language in ["Rust", "Python", "TypeScript"] {
        let config = json!({(language):{"enableExternalTemplates":true,"sql":{
            "templateDirectory":"views","outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
        }}});
        let output = generate(&sql_and_http_model(), &config, root).unwrap();
        assert_eq!(
            output.artifacts[Path::new("src/generated/report.txt")],
            b"Inventory"
        );
    }
}

#[test]
fn sql_deck_cannot_override_bundled_java_entity_on_another_backend() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut replacement = template();
    replacement["overrides"] = "java.sql.entity".into();
    deck(root, json!([replacement]));
    fs::write(root.join("views/api.txt"), "replacement").unwrap();
    let settings = json!({"python":{"enableExternalTemplates":true,"sql":{
        "templateDirectory":"classpath:java/src/db","additionalTemplatesDirectory":"views",
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }}});
    let error = generate(&sql_and_http_model(), &settings, root).unwrap_err();
    assert_eq!(
        error.message,
        "api: overriding java.sql.entity is unsupported; entity jobs require a table context"
    );
}

#[test]
fn http_deck_cannot_override_bundled_java_entity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut replacement = template();
    replacement["overrides"] = "java.sql.entity".into();
    deck(root, json!([replacement]));
    fs::write(root.join("views/api.txt"), "replacement").unwrap();
    let mut settings = config();
    settings["python"]["http"]["server"]["additionalTemplatesDirectory"] =
        "classpath:java/src/db".into();
    let error = generate(&model(), &settings, root).unwrap_err().message;
    assert!(
        error.contains("overriding java.sql.entity is unsupported"),
        "{error}"
    );
}

#[test]
fn source_edits_are_checked_before_returning_artifacts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(
        root,
        json!([template(),{"type":"static","id":"bytes","artifactKind":"test","filePath":"data","copyToPath":"data"}]),
    );
    fs::write(root.join("views/data"), [255, 0, 127]).unwrap();
    fs::write(
        root.join("views/api.txt"),
        concat!(
            "{{ service.name }}:{% for op in operations %}{{ op.name }}{% endfor %}",
            "{% include \"nested.txt\" %}{% include \"nested.txt\" %}",
        ),
    )
    .unwrap();
    fs::write(root.join("views/nested.txt"), "{% include \"part.txt\" %}").unwrap();
    let part = root.join("views/part.txt");
    fs::write(&part, "!").unwrap();
    let generator = smithplates::Generator::new(&config(), root).unwrap();
    let run = || generator.generate(&model());
    let result = run().unwrap();
    let path = Path::new("src/inventory/items.txt");
    assert_eq!(result.artifacts[path], b"Inventory:FindItem!!");
    assert_eq!(result.artifacts[Path::new("tests/data")], [255, 0, 127]);
    fs::write(&part, "{% if false %}{{ service.unknown }}{% endif %}").unwrap();
    let error = run().unwrap_err().to_string();
    assert!(
        error.contains("part.txt") && error.contains("unknown"),
        "{error}"
    );
    fs::remove_file(&part).unwrap();
    assert!(run().unwrap_err().message.contains("part.txt"));
    fs::write(&part, "{% include \"nested.txt\" %}").unwrap();
    assert!(
        run()
            .unwrap_err()
            .message
            .contains("include cycle at nested.txt")
    );
    fs::write(&part, "?").unwrap();
    assert_eq!(run().unwrap().artifacts[path], b"Inventory:FindItem??");
    assert!(!root.join("src").exists());
}

#[test]
fn reject_unsafe_sources_destinations_and_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(root, json!([template()]));
    fs::write(root.join("views/api.txt"), "safe").unwrap();
    let mut disabled = config();
    disabled["python"]["enableExternalTemplates"] = false.into();
    assert!(generate(&model(), &disabled, root).is_err());
    for (field, value) in [
        ("outputPath", "../escape"),
        ("outputPath", "/absolute"),
        ("outputPath", "a\\b"),
        ("outputPath", "{{modelShapeId}}"),
        ("template", "../outside"),
        ("overrides", "api"),
        ("overrides", "unknown"),
    ] {
        let mut item = template();
        item[field] = value.into();
        deck(root, json!([item]));
        assert!(
            generate(&model(), &config(), root).is_err(),
            "{field}={value}"
        );
    }
    let mut other = template();
    other["id"] = "api2".into();
    deck(root, json!([template(), other]));
    assert_eq!(
        generate(&model(), &config(), root).unwrap_err().message,
        "python.http.outputs[0] server: Duplicate resolved output path 'src/inventory/items.txt': api, api2"
    );
}

#[test]
fn file_directory_conflict_precedes_a_later_render_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let copy = |id: &str, path: &str| {
        json!({
            "type":"static", "id":id, "artifactKind":"src",
            "filePath":"data", "copyToPath":path
        })
    };
    for (first, second) in [("a", "a/b/c"), ("a/b/c", "a")] {
        deck(
            root,
            json!([copy("first", first), copy("second", second), template()]),
        );
        fs::write(root.join("views/data"), "same").unwrap();
        fs::write(root.join("views/api.txt"), "{{ service.unknown }}").unwrap();
        assert_eq!(
            generate(&model(), &config(), root).unwrap_err().message,
            format!("python.http.outputs[0] server: file and directory conflict: src/{second}")
        );
    }
}

#[test]
fn collision_across_entries_only_coalesces_equal_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(root, json!([template()]));
    fs::write(root.join("views/api.txt"), "{{ package }}").unwrap();
    let mut settings = config();
    let mut output = settings["python"]["http"]["outputs"][0].clone();
    output["packageName"] = "a".into();
    settings["python"]["http"]["outputs"] = json!([output, output]);
    let result = generate(&model(), &settings, root).unwrap();
    assert_eq!(result.artifacts.len(), 1);
    settings["python"]["http"]["outputs"][1]["packageName"] = "b".into();
    let error = generate(&model(), &settings, root).unwrap_err();
    assert_eq!(
        error.message,
        "python.http.outputs[1] server: path collision: src/inventory/items.txt has different content"
    );
}

#[test]
fn explicit_variant_selection_and_missing_resources() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut settings = config();
    let generate = || smithplates::generate(&model(), &config(), root);
    assert!(generate().unwrap_err().message.contains("views"));
    deck(root, json!([template()]));
    assert!(generate().unwrap_err().message.contains("api.txt"));
    fs::write(root.join("views/api.txt"), "{{ variant }}").unwrap();
    let deck = json!({"defaultVariant":"server","variants":{
        "server":[template()],"alternate":[template()]
    }});
    fs::write(root.join("views/outputs.json"), deck.to_string()).unwrap();
    let path = Path::new("src/inventory/items.txt");
    assert_eq!(generate().unwrap().artifacts[path], b"server");
    settings["python"]["http"]["server"]["webFramework"] = "alternate".into();
    assert_eq!(
        smithplates::generate(&model(), &settings, root)
            .unwrap()
            .artifacts[path],
        b"alternate"
    );
    settings["python"]["http"]["server"]["webFramework"] = "missing".into();
    assert!(
        smithplates::generate(&model(), &settings, root)
            .unwrap_err()
            .message
            .contains("unknown deck variant")
    );
}

#[test]
fn model_paths_cannot_escape_through_an_operation_tag() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(root, json!([template()]));
    fs::write(root.join("views/api.txt"), "body").unwrap();
    let mut input = model();
    input["shapes"]["sample#FindItem"]["traits"]["smithy.api#tags"] = json!(["../../secret"]);
    let err = generate(&input, &config(), root).unwrap_err();
    assert!(err.message.contains("unsafe"), "{err}");
}

#[test]
fn grouped_binding_namespaces_and_static_resource_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = model();
    input["shapes"]["shared#Item"]["members"]["details"] = json!({"target":"sample#Details"});
    input["shapes"]["sample#Details"] = json!({"type":"structure"});
    let mut item = template();
    item["binding"] = json!({"type":"model","groupBy":"all"});
    item["outputPath"] = "{{smithyNamespaceDir}}/list.txt".into();
    deck(root, json!([item]));
    fs::write(
        root.join("views/api.txt"),
        "{% for m in models %}{{ m.id }} {% endfor %}",
    )
    .unwrap();
    let run = || generate(&input, &config(), root);
    assert!(run().unwrap_err().message.contains("multiple namespaces"));
    item["outputPath"] = "{{rootNamespaceDir}}/list.txt".into();
    deck(root, json!([item]));
    assert_eq!(
        run().unwrap().artifacts[Path::new("src/generated/list.txt")],
        b"sample#Details shared#Item "
    );
    item["binding"] = json!({"type":"once"});
    item["outputPath"] = "{{modelNamespace}}/list.txt".into();
    deck(root, json!([item]));
    assert!(
        run()
            .unwrap()
            .artifacts
            .contains_key(Path::new("src/sample/list.txt"))
    );
    item["outputPath"] = "{{serviceName}}/list.txt".into();
    deck(root, json!([item]));
    assert!(run().unwrap_err().message.contains("unresolved"));
}

#[test]
fn split_targets_preserve_model_namespaces() {
    let settings = json!({"python":{"http":{"server":{"webFramework":"fastapi"},"client":{"httpLibrary":"httpx"},
    "rootNamespace":"","namespacePackages":true,"outputs":[
        {"sourceOutputDir":"models","targets":["models"],"namespaces":["shared"]},
        {"sourceOutputDir":"api","targets":["server"]},
        {"sourceOutputDir":"runtime","targets":["runtime"]},
        {"sourceOutputDir":"unused","targets":["client"],"tags":["other"]}
    ]}}});
    let out = generate(&model(), &settings, Path::new(".")).unwrap();
    let paths = out.artifacts.keys().collect::<Vec<_>>();
    assert!(
        paths.contains(&&PathBuf::from("models/shared/item.py")),
        "{paths:?}"
    );
    assert!(paths.contains(&&PathBuf::from("api/sample/inventory/app_factory.py")));
    assert!(paths.contains(&&PathBuf::from(
        "runtime/smithplates/codegen/http/client_auth.py"
    )));
    assert!(
        !paths
            .iter()
            .any(|p| p.starts_with("unused") || p.ends_with("sample/__init__.py"))
    );
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_expose_files_outside_the_deck() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    deck(root, json!([template()]));
    fs::write(root.join("private"), "private bytes").unwrap();
    std::os::unix::fs::symlink("../private", root.join("views/outside")).unwrap();
    fs::write(root.join("views/api.txt"), "{% include \"outside\" %}").unwrap();
    assert!(
        generate(&model(), &config(), root)
            .unwrap_err()
            .message
            .contains("outside")
    );
    deck(
        root,
        json!([{"type":"static","id":"copy","artifactKind":"src","filePath":"outside","copyToPath":"data"}]),
    );
    assert!(
        generate(&model(), &config(), root)
            .unwrap_err()
            .message
            .contains("outside")
    );
}

#[test]
fn imports_and_output_names_follow_effective_mixins() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = model();
    input["shapes"]["sample#Base"] = input["shapes"]["sample#Inventory"].take();
    input["shapes"]["sample#Base"]["traits"]["smithy.api#mixin"] = json!({});
    input["shapes"]["sample#Inventory"] =
        json!({"type":"service","mixins":[{"target":"sample#Base"}]});
    input["shapes"]["shared#Fields"] = input["shapes"]["shared#Item"].take();
    input["shapes"]["shared#Fields"]["traits"] = json!({"smithy.api#mixin":{}});
    let decimal = "123456789012345678901234567890.1234567890123456789";
    input["shapes"]["shared#Fields"]["members"]["text"]["traits"]["sample#exact"] =
        serde_json::from_str(decimal).unwrap();
    input["shapes"]["shared#Item"] = json!({"type":"structure","mixins":[{"target":"shared#Fields"}],
            "members":{"amount":{"target":"smithy.api#Integer"}}});
    let mut output = template();
    output["binding"] = json!({"type":"model","filters":[{"kind":"structure"}]});
    output["outputPath"] = "{{smithyNamespaceDir}}/{{modelFileName}}".into();
    deck(root, json!([output]));
    fs::write(
        root.join("views/api.txt"),
        "{{ service.name }}{% for field in model.fields %}:{{ field.ty }}{% endfor %}",
    )
    .unwrap();
    let generator = smithplates::Generator::new(&config(), root).unwrap();
    let path = "src/shared/item.py";
    let original = input.to_string();
    let result = generator.generate(&input).unwrap();
    assert_eq!(
        result.artifacts[Path::new(path)],
        b"Inventory:str:int | None"
    );
    let contexts = generator.inspect(&input, path).unwrap().to_string();
    assert!(contexts.contains(decimal));
    assert_eq!(input.to_string(), original);
    assert_eq!(generator.generate_owned(input.clone()).unwrap(), result);
    assert_eq!(
        generator.inspect_owned(input, path).unwrap().to_string(),
        contexts
    );
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn tree(root: &Path, path: &Path, out: &mut Generation) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            tree(root, &path, out)
        } else {
            out.artifacts.insert(
                path.strip_prefix(root).unwrap().into(),
                fs::read(path).unwrap(),
            );
        }
    }
}

#[test]
#[ignore = "requires projected inputs from scripts/parity/project.sh"]
fn native_and_stdin_match_for_every_projection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let mut count = 0;
    for lang in ["java", "rust", "typescript", "python"] {
        for fixture in fs::read_dir(root.join("rust/target/fixtures").join(lang)).unwrap() {
            let dir = fixture.unwrap().path();
            if !dir.is_dir() {
                continue;
            }
            let input = dir.join("model.json");
            let settings = dir.join("settings.json");
            let output = tempfile::tempdir().unwrap();
            let native = generate(&read(&input), &read(&settings), &root);
            if lang != "java" {
                let mut runtime = read(&settings);
                runtime[lang]["enableExternalTemplates"] = true.into();
                runtime[lang]["templateSourcesDirectory"] = "rust/generator/templates".into();
                let interpreted = generate(&read(&input), &runtime, &root);
                assert!(
                    native == interpreted,
                    "{}: runtime pages differ: {:?}",
                    dir.display(),
                    interpreted.err()
                );
            }
            let cli = Command::new(env!("CARGO_BIN_EXE_smithplates"))
                .env("SMITHY_ROOT_DIR", &root)
                .arg("--settings")
                .arg(settings)
                .arg("--output")
                .arg(output.path())
                .stdin(Stdio::from(fs::File::open(input).unwrap()))
                .output()
                .unwrap();
            let mut published = Generation::default();
            tree(output.path(), output.path(), &mut published);
            if dir.ends_with("http-additional-templates-path-collision") {
                assert!(!cli.status.success() && published.artifacts.is_empty());
                assert!(
                    native
                        .unwrap_err()
                        .message
                        .contains("Duplicate resolved output path")
                );
            } else {
                let expected = native.unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
                assert!(
                    cli.status.success(),
                    "{}: {}",
                    dir.display(),
                    String::from_utf8_lossy(&cli.stderr)
                );
                assert!(
                    expected.artifacts == published.artifacts,
                    "{}: native and stdin differ",
                    dir.display()
                );
                assert!(!expected.artifacts.is_empty());
            }
            count += 1;
        }
    }
    assert!(count >= 56);
}
