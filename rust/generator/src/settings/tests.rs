use super::{instrumented, normalize};
use serde_json::{Value, json};

fn outputs() -> Value {
    json!([{"sourceOutputDir": "src", "testOutputDir": "test"}])
}

fn client(language: &str, client: Value) -> Value {
    json!({language: {"http": {"client": client, "outputs": outputs()}}})
}

fn rejected(config: Value, expected: &[&str]) {
    let errors = normalize(&config).expect_err("invalid settings accepted");
    for text in expected {
        assert!(errors.contains(text), "missing {text:?} in:\n{errors}");
    }
}

#[test]
fn migration_engine_requires_python_sql_and_an_enabled_dialect() {
    let settings =
        |engine: Value| json!({"python":{"sql":{"outputs":outputs(),"migrationEngine":engine}}});
    for invalid in [
        Value::Null,
        json!(true),
        json!({"enabled":1}),
        json!({"enable":true}),
    ] {
        rejected(settings(invalid), &["python.sql.migrationEngine"]);
    }
    normalize(&settings(json!({"enabled":false}))).unwrap();
    let mut config = settings(json!({"enabled":true}));
    rejected(config.clone(), &["requires an enabled SQL dialect"]);
    config["python"]["sql"]["sqlite"] = json!({"enable":true,"migrationLocation":"db"});
    normalize(&config).unwrap();
    config["python"]["sql"]["templateDirectory"] = "classpath:custom".into();
    rejected(config.clone(), &["requires the bundled Python SQL deck"]);
    rejected(
        json!({"other":config["python"]}),
        &["supported only for python"],
    );
}

#[test]
fn migration_engine_replaces_only_enabled_runners() {
    use smithplates_sql_core::deck::{Source, compose};
    use std::path::Path;

    for (dialect, runner) in [
        ("sqlite", "sqlite_migrations.py"),
        ("postgres", "psycopg_migrations.py"),
    ] {
        let mut config = json!({"python":{"sql":{
            "outputs":outputs(), (dialect):{"enable":true,"migrationLocation":"db"}
        }}});
        for enabled in [false, true] {
            config["python"]["sql"]["migrationEngine"] = json!({"enabled":enabled});
            let settings = normalize(&config).unwrap();
            let python = &settings["python"];
            let target = smithplates_sql_core::planner::Target {
                language: "python",
                settings: python,
                root: Path::new("."),
                strategy: &smithplates_codegen_core::Strategy::new("python").unwrap(),
                asset: crate::planner::asset,
                include: smithplates_http_core::deck::include,
                protection: None,
            };
            let artifacts =
                compose(
                    &target,
                    &python["sql"]["outputs"][0],
                    smithplates_sql_core::Capabilities::for_backend::<
                        smithplates_sql_python::Generator,
                    >(),
                )
                .unwrap();
            let names = artifacts
                .iter()
                .filter(|a| a.id.contains("migration"))
                .map(|a| {
                    assert_eq!(matches!(a.source, Source::Copy(_)), enabled);
                    a.template.as_str()
                })
                .collect::<Vec<_>>();
            if enabled {
                assert_eq!(names, ["_migration_engine.py", runner]);
            } else {
                assert_eq!(names, [format!("{dialect}/migrations_service.ssp")]);
            }
        }
    }
}

#[test]
fn defaults_and_overrides_stay_at_their_original_scope() {
    let settings = json!({
        "python": {
            "sql": {"outputs": outputs(), "sqlite": {"migrationLocation": "unused.sql"}},
            "http": {
                "rootNamespace": "", "modelsPackageName": "shared",
                "server": {"packageName": "api"}, "client": {"mode": "both", "packageName": "sdk"},
                "outputs": [
                    {"sourceOutputDir": "a", "testOutputDir": "checks", "services": ["", "ns#A", "B"]},
                    {"sourceOutputDir": "b", "targets": ["client"], "tags": ["read"], "packageName": "custom"},
                    {"sourceOutputDir": "c", "targets": ["models", "models"], "namespaces": ["ns"], "services": [""]},
                    {"sourceOutputDir": "d", "targets": ["runtime"], "services": []}
                ]
            }
        },
        "rust": {"http": {"client": {}, "outputs": outputs()}},
        "typescript": {"http": {"client": {"httpLibrary": "axios"}, "outputs": outputs()}}
    });
    let result = normalize(&settings).unwrap();
    assert_eq!(normalize(&result).unwrap(), result);
    let sql = &result["python"]["sql"];
    assert_eq!(sql["rootNamespace"], "generated");
    assert_eq!(sql["sqlite"]["enable"], false);
    assert_eq!(sql["outputs"], outputs());
    assert!(sql.get("packageName").is_none());
    let http = &result["python"]["http"];
    assert_eq!(http["rootNamespace"], "");
    assert_eq!(http["modelsPackageName"], "shared");
    assert_eq!(http["namespacePackages"], false);
    assert_eq!(
        http["server"]["validation"],
        json!({"strict": true, "extra_fields": "ignore"})
    );
    assert_eq!(http["server"]["webFramework"], "fastapi");
    assert_eq!(http["server"]["packageName"], "api");
    assert_eq!(http["client"]["packageName"], "sdk");
    assert_eq!(http["client"]["mode"], "both");
    assert_eq!(http["client"]["httpLibrary"], "httpx");
    let entries = &http["outputs"];
    assert_eq!(entries[0]["services"], json!(["ns#A", "B"]));
    assert_eq!(entries[0]["testOutputDir"], "checks");
    assert!(entries[0].get("packageName").is_none());
    assert_eq!(entries[1]["packageName"], "custom");
    assert_eq!(entries[1]["testOutputDir"], "tests");
    assert_eq!(entries[2]["targets"], json!(["models"]));
    assert_eq!(entries[2]["namespaces"], json!(["ns"]));
    assert!(entries[2].get("services").is_none());
    assert!(entries[3].get("services").is_none());
    assert_eq!(
        result["rust"]["http"]["client"],
        json!({"httpLibrary":"reqwest", "mode":"async"})
    );
    assert_eq!(
        result["typescript"]["http"]["client"]["httpLibrary"],
        "axios"
    );
    assert_eq!(result["typescript"]["http"]["rootNamespace"], "generated");
}

#[test]
fn python_server_validation_overrides() {
    for extra in ["ignore", "allow", "forbid"] {
        let validation = json!({"strict": false, "extra_fields": extra});
        let result = normalize(&json!({"python": {"http": {
            "namespacePackages": true, "server": {"validation": validation}, "outputs": outputs()
        }}}))
        .unwrap();
        assert_eq!(result["python"]["http"]["server"]["validation"], validation);
        assert_eq!(result["python"]["http"]["namespacePackages"], true);
    }
}

#[test]
fn telemetry_inherits_signals_before_applying_the_switch() {
    let mut settings = json!({"python": {
        "openTelemetry": {"enabled": true, "traces": false},
        "http": {
            "server": {"openTelemetry": {"metrics": false}},
            "client": {"openTelemetry": {"metrics": false, "traces": true}},
            "outputs": outputs()
        },
        "sql": {"outputs": outputs()}
    }});
    let normalized = normalize(&settings).unwrap();
    let python = &normalized["python"];
    for language in [&settings["python"], python] {
        assert!(!instrumented(language, "server"));
        assert!(instrumented(language, "client"));
        assert!(instrumented(language, "sql"));
        assert!(!instrumented(language, "models"));
    }
    assert_eq!(
        python["http"]["client"]["openTelemetry"],
        json!({"enabled":true,"traces":true,"metrics":false})
    );
    assert_eq!(
        python["sql"]["openTelemetry"],
        json!({"enabled":true,"traces":false,"metrics":true})
    );
    settings["python"]["openTelemetry"]["enabled"] = false.into();
    settings["python"]["sql"]["openTelemetry"] = json!({"enabled":true});
    let result = normalize(&settings).unwrap();
    assert!(instrumented(&result["python"], "sql"));
    assert!(!instrumented(&result["python"], "client"));
    assert_eq!(
        result["python"]["http"]["client"]["openTelemetry"]["traces"],
        false
    );
    assert_eq!(result["python"]["sql"]["openTelemetry"]["traces"], false);
    assert_eq!(result["python"]["sql"]["openTelemetry"]["metrics"], true);
    let sql_only = normalize(
        &json!({"python": {"sql": {"outputs": outputs()}, "openTelemetry":{"enabled":true}}}),
    )
    .unwrap();
    assert!(!instrumented(&sql_only["python"], "client"));
    assert!(instrumented(&sql_only["python"], "sql"));
}

#[test]
fn malformed_and_misplaced_telemetry_reports_each_path() {
    rejected(
        json!({
            "openTelemetry": {},
            "rust": {"http":{"client":{"openTelemetry":{}}, "outputs":outputs()}},
            "python": {
                "openTelemetry": {"logs":true,"enabled":1},
                "http":{"openTelemetry":{}, "server":{"openTelemetry":null},
                        "client":{"openTelemetry":{"metrics":null}}, "outputs":outputs()},
                "sql":{"sqlite":{"openTelemetry":{}}, "openTelemetry":{"traces":"yes"},
                       "outputs":[{"openTelemetry":{}}]}
            }
        }),
        &[
            "smithplates.openTelemetry",
            "rust.http.client.openTelemetry",
            "python.openTelemetry.logs",
            "python.openTelemetry.enabled",
            "python.http.openTelemetry",
            "python.http.server.openTelemetry",
            "python.http.client.openTelemetry.metrics",
            "python.sql.sqlite.openTelemetry",
            "python.sql.openTelemetry.traces",
            "python.sql.outputs[0].openTelemetry",
        ],
    );
}

#[test]
fn rust_bindings_only_settings_round_trip() {
    let settings = normalize(&client("rust", json!({"bindingsOnly":true}))).unwrap();
    assert_eq!(settings["rust"]["http"]["client"]["bindingsOnly"], true);
    assert_eq!(normalize(&settings).unwrap(), settings);
}

#[test]
fn client_library_and_mode_combinations() {
    for library in ["httpx", "httpx2"] {
        for mode in ["sync", "async", "both"] {
            let client_settings = json!({"httpLibrary":library, "mode":mode});
            let result = normalize(&client("python", client_settings)).unwrap();
            assert_eq!(result["python"]["http"]["client"]["mode"], mode);
            assert!(!instrumented(&result["python"], "client"));
        }
    }
    for (language, options, expected) in [
        ("typescript", json!({}), "explicit selection"),
        (
            "typescript",
            json!({"httpLibrary":"fetch","mode":"both"}),
            "fetch.sync",
        ),
        ("rust", json!({"mode":"sync"}), "reqwest.sync"),
        ("rust", json!({"mode":"both"}), "reqwest.sync"),
        (
            "python",
            json!({"httpLibrary":"aiohttp"}),
            "unknown deck variant 'aiohttp'",
        ),
        (
            "python",
            json!({"mode":"blocking"}),
            "unsupported HTTP client mode 'blocking'",
        ),
    ] {
        rejected(client(language, options), &[expected]);
    }
}

#[test]
fn split_fields_require_exact_case_and_non_null_values() {
    for key in [
        "namespacePackages",
        "NamespacePackages",
        "tags",
        "Tags",
        "targets",
        "Targets",
        "namespaces",
        "Namespaces",
    ] {
        let mut config = client("python", json!({}));
        let http = &mut config["python"]["http"];
        if key.eq_ignore_ascii_case("namespacePackages") {
            http[key] = if key == "namespacePackages" {
                Value::Null
            } else {
                true.into()
            };
        } else {
            http["outputs"][0][key] = if key.starts_with(char::is_uppercase) {
                json!(["models"])
            } else {
                Value::Null
            };
        }
        rejected(config, &[key, "exact case and be non-null"]);
    }
}

#[test]
fn selectors_and_output_roots_are_validated_together() {
    rejected(
        json!({"python":{"http":{"server":{},"outputs":[
        {"targets":["client"], "services":[7]},
        {"targets":["models","server"],"namespaces":["ns"],"tags":[" "]},
        {"targets":["other"]}, {"targets":[],"tags":[],"namespaces":[]},
        {"sourceOutputDir":"src","tags":["items"]},
        false
    ]}, "sql":{"outputs":[{"sourceOutputDir":"src","targets":["models"]}]}}}),
        &[
            "outputs[0].targets[0] requires http.client",
            "outputs[0].services[0]",
            "outputs[0] requires `sourceOutputDir`",
            "outputs[1].namespaces requires targets [models]",
            "outputs[1].tags[0]",
            "unknown HTTP output target 'other'",
            "outputs[3].targets",
            "outputs[3].tags",
            "outputs[3].namespaces",
            "outputs[4] requires `testOutputDir`",
            "outputs[5] must be an object",
            "sql.outputs[0] contains unknown key(s) 'targets'",
            "sql.outputs[0] requires `testOutputDir`",
        ],
    );
}

#[test]
fn independent_configuration_errors_accumulate() {
    rejected(json!(null), &["JSON object"]);
    rejected(json!({}), &["at least one language"]);
    rejected(
        json!({
            "http":{"python":{}}, "empty":{}, "invalid": false,
            "python":{"sourceOutputDir":"out", "http":{"server":{"webFramework":"flask",
                "validation":{"extra_fields":"reject","strict":"no","extra":true}, "outputs":[]},
                "client":{"webFramework":"fastapi"}, "outputs":[]},
                "sql":{"sqlite":{"enable":true}, "postgres":{"enable":true,"migrationLocation":"one.sql"}}},
            "rust":{"http":{"namespacePackages":false,"server":{"validation":{}},"outputs":outputs()}},
            "typescript":{"http":{"outputs":outputs()}}
        }),
        &[
            "smithplates.http contains unknown key 'python'",
            "smithplates.empty requires",
            "smithplates.invalid must be an object",
            "python.sourceOutputDir",
            "flask",
            "server.validation.extra_fields",
            "server.validation.strict",
            "unknown key(s) 'extra'",
            "server contains unknown key(s) 'outputs'",
            "client contains unknown key(s) 'webFramework'",
            "python.http requires at least one entry",
            "sql.sqlite requires `migrationLocation`",
            "sql.postgres.migrationLocation",
            "python.sql requires at least one entry",
            "rust.http.namespacePackages",
            "rust.http.server.validation",
            "typescript.http requires `server` and/or `client`",
        ],
    );
}

#[test]
fn migration_conflicts_only_consider_enabled_dialects() {
    let mut config = json!({
        "python":{"sql":{"sqlite":{"enable":true,"migrationLocation":"db"},"outputs":outputs()}},
        "custom":{"sql":{"templateDirectory":"classpath:custom/db", "sqlite":{"enable":true,"migrationLocation":"other"},"outputs":outputs()}}
    });
    rejected(
        config.clone(),
        &[
            "conflicting sqlite migrationLocation",
            "python=db",
            "custom=other",
        ],
    );
    config["custom"]["sql"]["sqlite"]["enable"] = false.into();
    let result = normalize(&config).unwrap();
    assert!(result["custom"]["sql"].get("rootNamespace").is_none());
}

#[test]
fn dialect_free_and_multi_dialect_sql_preserve_output_overrides() {
    let mut sql = json!({
        "packageName":"store", "rootNamespace":"",
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"test","services":["", "Db"],"packageName":"special"}]
    });
    for key in [None, Some("sqlite"), Some("postgres")] {
        if let Some(key) = key {
            sql[key] = json!({"enable":true, "migrationLocation":format!("migrations/{key}")});
        }
        let result = normalize(&json!({"python":{"sql":sql}})).unwrap();
        let target = &result["python"]["sql"];
        assert_eq!(target["rootNamespace"], "");
        assert_eq!(target["packageName"], "store");
        assert_eq!(target["outputs"][0]["packageName"], "special");
        assert_eq!(target["outputs"][0]["services"], json!(["Db"]));
        assert_eq!(target.get("sqlite"), sql.get("sqlite"));
        assert_eq!(target.get("postgres"), sql.get("postgres"));
    }
}

#[test]
fn malformed_fields_do_not_hide_errors_in_other_blocks() {
    rejected(
        json!({
            "python": {
                "sql":{"sqlite":{"enable":"yes","migrationLocation":false}, "postgres":0, "outputs":"src"},
                "http":{"rootNamespace":[], "namespacePackages":"true", "server":{"validation":true},
                    "client":{"httpLibrary":{}, "mode":false}, "outputs":[
                        {"sourceOutputDir":1, "testOutputDir":[], "services":"Service", "tags":{}, "targets":[1]},
                        {"packageName":false, "namespaces":[false]}
                    ]}
            },
            "rust":{"http":"client","sql":null}
        }),
        &[
            "sql.sqlite.enable must be a boolean",
            "sql.sqlite.migrationLocation must be a string",
            "sql.postgres must be an object",
            "sql.outputs must be an array",
            "http.rootNamespace must be a string",
            "http.namespacePackages must be a boolean",
            "server.validation must be an object",
            "client.httpLibrary must be a string",
            "client.mode must be a string",
            "outputs[0].sourceOutputDir must be a string",
            "outputs[0].testOutputDir must be a string",
            "outputs[0].services must be an array",
            "outputs[0].tags must be an array",
            "outputs[0].targets[0] must be a string",
            "outputs[1].packageName must be a string",
            "outputs[1].namespaces[0] must be a string",
            "rust.http must be an object",
            "rust.sql must be an object",
        ],
    );
}

#[test]
fn filesystem_opt_in_is_per_language_and_custom_decks_choose_variants() {
    let mut config = json!({
        "python":{"http":{"server":{"additionalTemplatesDirectory":"custom/server"},
            "client":{"templateDirectory":"file:/templates/client"},"outputs":outputs()},
            "sql":{"additionalTemplatesDirectory":"file:db","outputs":outputs()}},
        "custom":{"enableExternalTemplates":true,"http":{"client":{"templateDirectory":"my/deck","mode":"both"},"outputs":outputs()}}
    });
    rejected(
        config.clone(),
        &[
            "enableExternalTemplates",
            "server.additionalTemplatesDirectory",
            "client.templateDirectory",
            "sql.additionalTemplatesDirectory",
        ],
    );
    config["python"]["enableExternalTemplates"] = true.into();
    let result = normalize(&config).unwrap();
    assert_eq!(result["custom"], config["custom"]);
    assert!(
        result["python"]["http"]["client"]
            .get("httpLibrary")
            .is_none()
    );
    let custom = json!({"templateDirectory":"classpath:custom","additionalTemplatesDirectory":"classpath:extra","httpLibrary":"other"});
    assert!(normalize(&client("custom", custom)).is_ok());
    let root = json!({"templateDirectory":"classpath:custom/src/http/client"});
    assert!(normalize(&client("custom", root)).is_ok());
    rejected(
        client("custom", json!({})),
        &["custom.http.client requires `templateDirectory`"],
    );
}

#[test]
fn sql_provider_policy_hooks_apply_to_combined_settings() {
    let config = json!({"java":{"sql":{"outputs":outputs()}}});
    assert_eq!(
        normalize(&config).unwrap()["java"]["sql"]["rootNamespace"],
        "generated"
    );
    let mut replacement = json!({"java":{
        "enableExternalTemplates":true,
        "sql":{"templateDirectory":".","outputs":outputs()}
    }});
    let normalized = normalize(&replacement).unwrap();
    assert!(normalized["java"]["sql"].get("rootNamespace").is_none());
    replacement["java"]["sql"]["rootNamespace"] = "custom".into();
    assert_eq!(
        normalize(&replacement).unwrap()["java"]["sql"]["rootNamespace"],
        "custom"
    );

    let error = normalize(&json!({"java":{"sql":{
        "outputs":outputs(), "openTelemetry":{"enabled":true}
    }}}))
    .unwrap_err();
    assert_eq!(
        error,
        "smithplates.java.sql.openTelemetry is supported only for python"
    );
    let error = normalize(&json!({"java":{
        "sql":{"outputs":outputs()}, "openTelemetry":{"enabled":true}
    }}))
    .unwrap_err();
    assert_eq!(
        error,
        "smithplates.java.openTelemetry is supported only for python"
    );

    let config = json!({
        "python":{"sql":{
            "outputs":outputs(),
            "sqlite":{"enable":true,"migrationLocation":"schema/sqlite"},
            "migrationDiff":{
                "baseline":"old.json",
                "outputDirectory":"schema/sqlite",
                "version":2
            }
        }},
        "custom":{"sql":{
            "templateDirectory":"classpath:custom/db",
            "sqlite":{"enable":true,"migrationLocation":"schema/sqlite"},
            "outputs":outputs()
        }}
    });
    let error = normalize(&config).unwrap_err();
    for target in ["python", "custom"] {
        assert!(
            error.contains(&format!(
                "smithplates.python.sql.migrationDiff.outputDirectory must be separate from {target}.sql.sqlite.migrationLocation"
            )),
            "{error}"
        );
    }

    let error = normalize(&json!({"python":{"sql":{
        "outputs":outputs(),
        "sqlite":{"enable":true,"migrationLocation":"db"},
        "migrationDiff":{
            "baseline":"old.json",
            "outputDirectory":"changes",
            "version":1
        }
    }}}))
    .unwrap_err();
    assert!(
        error.contains("smithplates.python.sql.migrationDiff: version must be an Integer >= 2"),
        "{error}"
    );
}

#[test]
fn shared_sql_model_decks_keep_bundled_defaults_and_errors() {
    let config = json!({"rust":{"sql":{
        "templateDirectory":"classpath:rust/src/http/models",
        "outputs":outputs()
    }}});
    let normalized = normalize(&config).unwrap();
    assert_eq!(normalized["rust"]["sql"]["rootNamespace"], "generated");
    let error = normalize(&json!({
        "rust":{"sql":{"outputs":outputs()}},
        "Python":{"sql":{"outputs":outputs()}},
        "typescript":{"sql":{"outputs":outputs()}}
    }))
    .unwrap_err();
    assert_eq!(
        error,
        concat!(
            "smithplates.rust.sql: missing codegen output deck: classpath:rust/src/db/outputs.json; specify `templateDirectory`\n",
            "smithplates.Python.sql: missing codegen output deck: classpath:Python/src/db/outputs.json; specify `templateDirectory`\n",
            "smithplates.typescript.sql: missing codegen output deck: classpath:typescript/src/db/outputs.json; specify `templateDirectory`"
        )
    );
}

#[test]
fn sql_appends_namespace_after_inherited_telemetry() {
    let config = json!({"python":{"sql":{"outputs":outputs()}}});
    let normalized = normalize(&config).unwrap();
    let sql = normalized["python"]["sql"].as_object().unwrap();
    assert_eq!(
        sql.keys().collect::<Vec<_>>(),
        ["outputs", "openTelemetry", "rootNamespace"]
    );
}

#[test]
fn legacy_optional_nulls_and_feature_case() {
    let result = normalize(&json!({"python": {"HTTP": {
        "client":{"mode":null,"httpLibrary":null}, "server":null, "rootNamespace":null,
        "outputs":[{"sourceOutputDir":"src","targets":["client"],"testOutputDir":null}]
    }}}))
    .unwrap();
    let http = &result["python"]["http"];
    assert_eq!(http["client"]["mode"], "async");
    assert!(http.get("server").is_none());
    assert_eq!(http["outputs"][0]["testOutputDir"], "tests");
    rejected(
        json!({"python":{"HTTP":{},"http":{}}}),
        &["duplicate `http`"],
    );
}
