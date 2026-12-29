//! HTTP output selection through the public, in-memory generator.
use serde_json::{Value, json};
use smithplates::{Generation, generate};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn catalog() -> Value {
    json!({"smithy":"2.0","shapes":{
        "catalog#Catalog":{
            "type":"service","version":"1","traits":{"smithplates.codegen.http#httpService":{}},
            "operations":[{"target":"catalog#Put"},{"target":"catalog#ListItems"}]
        },
        "catalog#Put":{
            "type":"operation","input":{"target":"catalog#WriteInput"},
            "traits":{"smithy.api#tags":["write"],"smithy.api#http":{"method":"POST","uri":"/items","code":200}}
        },
        "catalog#ListItems":{
            "type":"operation","output":{"target":"catalog#ReadOutput"},
            "traits":{"smithy.api#auth":[],"smithy.api#readonly":{},"smithy.api#tags":["read","secondary"],
                      "smithy.api#http":{"method":"GET","uri":"/items","code":200}}
        },
        "catalog#WriteInput":{"type":"structure","members":{
            "item":{"target":"shared#Item","traits":{"smithy.api#required":{}}}
        }},
        "catalog#ReadOutput":{"type":"structure","members":{"item":{"target":"shared#Item"}}},
        "shared#Item":{"type":"structure","members":{
            "name":{"target":"smithy.api#String","traits":{"smithy.api#required":{},"smithy.api#length":{"min":1}}}
        }},
        "shared#Unused":{"type":"structure"}
    }})
}

fn settings(outputs: Value) -> Value {
    json!({"python":{"openTelemetry":{"enabled":true},"http":{
        "namespacePackages":true,"server":{},"client":{"mode":"both"},"outputs":outputs
    }}})
}

fn combined() -> Value {
    json!([{"sourceOutputDir":"all","testOutputDir":"tests"}])
}

fn render(config: &Value) -> Generation {
    generate(&catalog(), config, Path::new(".")).unwrap()
}

fn source<'a>(out: &'a Generation, path: &str) -> &'a str {
    let bytes = out
        .artifacts
        .get(Path::new(path))
        .unwrap_or_else(|| panic!("missing {path}"));
    std::str::from_utf8(bytes).unwrap()
}

fn contains(out: &Generation, path: &str, text: &str) {
    assert!(source(out, path).contains(text), "{path} missing {text:?}");
}

// Strip only the distribution directory. A duplicate import path is a failure
// even when both distributions would install identical bytes.
fn joined(out: &Generation) -> BTreeMap<&Path, &[u8]> {
    let mut files = BTreeMap::new();
    for (path, bytes) in &out.artifacts {
        let mut parts = path.components();
        parts.next().unwrap();
        let relative = parts.as_path();
        assert!(
            files.insert(relative, bytes.as_slice()).is_none(),
            "multiple owners: {relative:?}"
        );
    }
    files
}

fn assert_same_files(actual: BTreeMap<&Path, &[u8]>, expected: BTreeMap<&Path, &[u8]>) {
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in expected {
        assert!(actual[path] == bytes, "changed content: {path:?}");
    }
}

#[test]
fn split_roots_reproduce_combined_output_with_unique_ownership() {
    let mut config = settings(combined());
    config["python"]["http"]
        .as_object_mut()
        .unwrap()
        .remove("namespacePackages");
    let all = render(&config);
    let mut expected = joined(&all);
    assert!(expected.remove(Path::new("catalog/__init__.py")).is_some());

    let split = render(&settings(json!([
        {"targets":["client"],"services":["Catalog"],"sourceOutputDir":"client"},
        {"targets":["server"],"services":["catalog#Catalog"],"sourceOutputDir":"server"},
        {"targets":["models"],"namespaces":["catalog"],"sourceOutputDir":"models"},
        {"targets":["models"],"namespaces":["shared"],"sourceOutputDir":"shared"},
        {"targets":["runtime"],"sourceOutputDir":"runtime"}
    ])));
    for path in [
        "client/catalog/catalog/client/__init__.py",
        "server/catalog/catalog/apis/__init__.py",
        "models/catalog/catalog/model_validation.py",
        "runtime/smithplates/codegen/_otel_server.py",
        "runtime/smithplates/codegen/http/client_auth.py",
        "runtime/smithplates/codegen/http/server_auth.py",
        "runtime/smithplates/codegen/http/http_problem.py",
    ] {
        source(&split, path);
    }
    contains(&split, "shared/shared/item.py", "_SmithplatesRequest");
    for path in split.artifacts.keys().filter(|p| p.starts_with("runtime")) {
        assert!(path.starts_with("runtime/smithplates/codegen"), "{path:?}");
    }
    assert_same_files(joined(&split), expected);
}

#[test]
fn model_selection_is_exact_and_preserves_imports_for_excluded_namespaces() {
    let mut model = catalog();
    model["shapes"]["shared#Item"]["members"]["details"] =
        json!({"target":"shared.detail#Details"});
    model["shapes"]["shared.detail#Details"] = json!({"type":"structure"});
    let config = settings(json!([
        {"sourceOutputDir":"items","targets":["models"],"namespaces":["shared"]},
        {"sourceOutputDir":"catalog","targets":["models"],"namespaces":["catalog"],"tags":["write"]},
        {"sourceOutputDir":"miss","targets":["models"],"namespaces":["Shared"]},
        {"sourceOutputDir":"all","targets":["models"],"tags":["write"]}
    ]));
    let out = generate(&model, &config, Path::new(".")).unwrap();
    let actual: BTreeSet<_> = out.artifacts.keys().map(|p| p.to_str().unwrap()).collect();
    assert_eq!(
        actual,
        BTreeSet::from([
            "items/shared/item.py",
            "catalog/catalog/write_input.py",
            "catalog/catalog/catalog/model_validation.py",
            "all/catalog/write_input.py",
            "all/catalog/catalog/model_validation.py",
            "all/shared/item.py",
            "all/shared/detail/details.py",
        ])
    );
    contains(
        &out,
        "items/shared/item.py",
        "from generated.shared.detail.details import Details",
    );
    contains(
        &out,
        "catalog/catalog/write_input.py",
        "from generated.shared.item import Item",
    );
}

#[test]
fn tags_scope_handlers_bindings_registries_and_transitive_models() {
    let out = render(&settings(
        json!([{"sourceOutputDir":"out","testOutputDir":"tests","tags":["write"]}]),
    ));
    for path in [
        "out/catalog/catalog/apis/write_api.py",
        "out/catalog/catalog/client/write_sync_client.py",
        "out/catalog/write_input.py",
        "out/shared/item.py",
    ] {
        source(&out, path);
    }
    for (path, bytes) in &out.artifacts {
        let text = std::str::from_utf8(bytes).unwrap();
        assert!(!path.to_str().unwrap().contains("read_"), "{path:?}");
        assert!(
            !text.contains("ListItems") && !text.contains("ReadApi"),
            "{path:?}"
        );
    }
    let server = render(&settings(
        json!([{"targets":["server"],"sourceOutputDir":"out","tags":["write"]}]),
    ));
    let route = "out/catalog/catalog/apis/write_api.py";
    assert_eq!(source(&server, route), source(&out, route));
    assert!(
        !server
            .artifacts
            .contains_key(Path::new("out/shared/item.py"))
    );
    let all = render(&settings(combined()));
    let both = render(&settings(
        json!([{"sourceOutputDir":"all","testOutputDir":"tests","tags":["read","write"]}]),
    ));
    assert_same_files(joined(&both), joined(&all));
}

#[test]
fn unmatched_or_secondary_tags_emit_nothing_including_runtime_helpers() {
    for tag in ["missing", "secondary"] {
        for entry in [
            json!({"tags":[tag],"sourceOutputDir":"out","testOutputDir":"tests"}),
            json!({"tags":[tag],"sourceOutputDir":"out","targets":["server"]}),
            json!({"tags":[tag],"sourceOutputDir":"out","targets":["client","runtime","models"]}),
        ] {
            assert!(
                render(&settings(json!([entry]))).artifacts.is_empty(),
                "{entry}"
            );
        }
    }
}

#[test]
fn overlapping_client_outputs_keep_service_local_binding_names() {
    let mut model = catalog();
    let shapes = &mut model["shapes"];
    shapes["stock#Archive"] = json!({
        "type":"service","version":"1","traits":{"smithplates.codegen.http#httpService":{}},
        "operations":[{"target":"stock#ReadStock"}]
    });
    shapes["stock#ReadStock"] = json!({
        "type":"operation","output":{"target":"stock#list_items_binding"},
        "traits":{"smithy.api#tags":["read"],"smithy.api#http":{"method":"GET","uri":"/stock"}}
    });
    shapes["stock#list_items_binding"] = json!({"type":"structure"});
    let config = settings(json!([
        {"targets":["client"],"sourceOutputDir":"out"},
        {"targets":["client"],"sourceOutputDir":"out","services":["Catalog"]}
    ]));
    let files = generate(&model, &config, Path::new(".")).unwrap();
    for module in ["read_client", "read_sync_client"] {
        contains(
            &files,
            &format!("out/catalog/catalog/client/{module}.py"),
            "_responses.list_items_binding.parse(",
        );
    }
}

#[test]
fn client_keys_and_smithy_aliases_must_be_unique_across_tags() {
    for (first, second, key) in [
        ("Get_Url", "GetUrl", "get_url"),
        ("Id", "id_", "id_"),
        ("GetUrl", "get_url", "get_url"),
    ] {
        let mut model = catalog();
        let shapes = &mut model["shapes"];
        let (a, b) = (format!("catalog#{first}"), format!("catalog#{second}"));
        shapes[&a] = shapes["catalog#Put"].clone();
        shapes[&b] = shapes["catalog#ListItems"].clone();
        shapes["catalog#Catalog"]["operations"] = json!([{"target":a},{"target":b}]);
        let config = settings(json!([{"targets":["client"],"sourceOutputDir":"out"}]));
        let error = generate(&model, &config, Path::new(".")).unwrap_err();
        for text in [&format!("ambiguous Python operation key '{key}'"), &a, &b] {
            assert!(error.message.contains(text), "{error}");
        }
    }
}

#[test]
fn services_and_tags_intersect_before_computing_model_dependencies() {
    let mut model = catalog();
    model["shapes"]["stock#Inventory"] = json!({
        "type":"service","version":"1","traits":{"smithplates.codegen.http#httpService":{}},
        "operations":[{"target":"stock#ReadStock"}]
    });
    model["shapes"]["stock#ReadStock"] = json!({
        "type":"operation","output":{"target":"stock#Quantity"},
        "traits":{"smithy.api#tags":["read"],"smithy.api#http":{"method":"GET","uri":"/stock","code":200}}
    });
    model["shapes"]["stock#Quantity"] = json!({"type":"structure","members":{
        "count":{"target":"smithy.api#Integer"}
    }});
    let config = settings(json!([
        {"targets":["models"],"sourceOutputDir":"a","services":["Catalog"],"tags":["read"]},
        {"targets":["models"],"sourceOutputDir":"b","services":["stock#Inventory"],"tags":["read"]},
        {"targets":["models"],"sourceOutputDir":"c","services":["Inventory"],"tags":["write"]}
    ]));
    let files = generate(&model, &config, Path::new(".")).unwrap();
    let paths: BTreeSet<_> = files
        .artifacts
        .keys()
        .map(|p| p.to_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        BTreeSet::from([
            "a/catalog/catalog/model_validation.py",
            "a/catalog/read_output.py",
            "a/shared/item.py",
            "b/stock/inventory/model_validation.py",
            "b/stock/quantity.py",
        ])
    );
}

#[test]
fn typescript_split_preserves_cross_namespace_imports_for_both_transports() {
    for library in ["fetch", "axios"] {
        let run = |outputs: Value| {
            render(&json!({"typescript":{"http":{
                "rootNamespace":"app.sdk","client":{"httpLibrary":library},"outputs":outputs
            }}}))
        };
        let split = run(json!([
            {"sourceOutputDir":"client","targets":["client"]},
            {"sourceOutputDir":"types","targets":["models"],"namespaces":["catalog"]},
            {"sourceOutputDir":"items","targets":["models"],"namespaces":["shared"]},
            {"sourceOutputDir":"runtime","targets":["runtime"]}
        ]));
        contains(
            &split,
            "types/catalog/writeInput.ts",
            r#"from "app/sdk/shared/item""#,
        );
        contains(
            &split,
            "client/catalog/catalog/clients/writeClient.ts",
            r#"from "app/sdk/catalog/writeInput""#,
        );
        source(&split, "items/shared/item.ts");
        source(&split, "runtime/smithplates/codegen/http/httpProblem.ts");
        assert_same_files(joined(&split), joined(&run(combined())));
    }
}

#[test]
fn package_overrides_are_local_to_the_entry_and_side() {
    let mut config = settings(json!([
        {"targets":["client"],"packageName":"first","sourceOutputDir":"a"},
        {"targets":["client"],"packageName":"second","sourceOutputDir":"b"},
        {"targets":["client","server"],"sourceOutputDir":"c"}
    ]));
    config["python"]["http"]["client"]["packageName"] = json!("sdk");
    config["python"]["http"]["server"]["packageName"] = json!("api");
    let files = render(&config);
    for (dir, package) in [("a", "first"), ("b", "second"), ("c", "sdk")] {
        contains(
            &files,
            &format!("{dir}/catalog/catalog/client/client_response.py"),
            &format!("from {package}.catalog.client.operation_bindings import"),
        );
    }
    contains(
        &files,
        "c/catalog/catalog/api_response.py",
        "from api.catalog.operation_bindings import",
    );
}

#[test]
fn service_package_override_preserves_model_and_runtime_import_roots() {
    let mut config =
        settings(json!([{"targets":["client"],"packageName":"sdk","sourceOutputDir":"a"}]));
    config["python"]["http"]["rootNamespace"] = json!("app.v2");
    let files = render(&config);
    let response = "a/catalog/catalog/client/client_response.py";
    contains(
        &files,
        response,
        "from sdk.catalog.client.operation_bindings import",
    );
    contains(
        &files,
        response,
        "from app.v2.catalog.read_output import ReadOutput",
    );
    contains(
        &files,
        response,
        "from app.v2.smithplates.codegen import _otel",
    );
    contains(
        &files,
        "a/catalog/catalog/client/write_client.py",
        "from app.v2.shared.item import Item",
    );
}

#[test]
fn models_package_override_applies_to_model_server_and_client_references() {
    let mut config = settings(json!([
        {"targets":["models"],"sourceOutputDir":"types"},
        {"targets":["client"],"sourceOutputDir":"sdk"},
        {"targets":["server"],"sourceOutputDir":"api"}
    ]));
    config["python"]["http"]["modelsPackageName"] = json!("domain.types");
    let out = render(&config);
    contains(
        &out,
        "types/catalog/write_input.py",
        "from domain.types.item import Item",
    );
    contains(
        &out,
        "api/catalog/catalog/apis/write_api.py",
        "from domain.types.write_input import WriteInput",
    );
    contains(
        &out,
        "sdk/catalog/catalog/client/client_response.py",
        "from domain.types.read_output import ReadOutput",
    );
    contains(
        &out,
        "sdk/catalog/catalog/client/write_client.py",
        "from domain.types.item import Item",
    );
}

fn invalid_settings(config: &Value, field: &str) {
    let error = generate(&catalog(), config, Path::new(".")).unwrap_err();
    assert_eq!(error.stage, "settings", "{error}");
    assert!(
        error.message.to_lowercase().contains(&field.to_lowercase()),
        "{field}: {error}"
    );
}

#[test]
fn packaging_and_selector_names_are_case_sensitive_and_null_is_invalid() {
    for value in [true, false] {
        let config = json!({"typescript":{"http":{
            "namespacePackages":value,"client":{"httpLibrary":"fetch"},"outputs":combined()
        }}});
        invalid_settings(&config, "namespacePackages");
    }
    for (field, value) in [
        ("NamespacePackages", json!(true)),
        ("namespacePackages", Value::Null),
        ("namespacePackages", json!("true")),
    ] {
        let mut config = settings(combined());
        let http = config["python"]["http"].as_object_mut().unwrap();
        http.remove("namespacePackages");
        http.insert(field.into(), value);
        invalid_settings(&config, field);
    }
    for (field, wrong, value) in [
        ("targets", "Targets", "client"),
        ("namespaces", "Namespaces", "catalog"),
        ("tags", "Tags", "write"),
    ] {
        for (key, data) in [(field, Value::Null), (wrong, json!([value]))] {
            let mut outputs = combined();
            if field == "namespaces" {
                outputs[0]["targets"] = json!(["models"]);
            }
            outputs[0][key] = data;
            invalid_settings(&settings(outputs), field);
        }
    }
}

#[test]
fn invalid_or_empty_selectors_cannot_expand_to_all_outputs() {
    for (selector, field) in [
        (json!({"targets":["unknown"]}), "targets"),
        (json!({"targets":["client"]}), "client"),
        (json!({"targets":[]}), "targets"),
        (
            json!({"targets":["server"],"namespaces":["catalog"]}),
            "namespaces",
        ),
        (
            json!({"targets":["models","server"],"namespaces":["catalog"]}),
            "namespaces",
        ),
        (json!({"targets":["models"],"namespaces":[]}), "namespaces"),
        (json!({"tags":[]}), "tags"),
        (json!({"tags":[" "]}), "tags"),
    ] {
        let mut outputs = combined();
        outputs[0]
            .as_object_mut()
            .unwrap()
            .extend(selector.as_object().unwrap().clone());
        let config = json!({"python":{"http":{"server":{},"outputs":outputs}}});
        invalid_settings(&config, field);
    }
}

fn extra_deck(entries: Value) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("extra");
    fs::create_dir_all(dir.join("models")).unwrap();
    fs::write(
        dir.join("outputs.json"),
        json!({"shared":entries}).to_string(),
    )
    .unwrap();
    fs::write(dir.join("helper.py"), "# client\n").unwrap();
    fs::write(dir.join("models/helper.py"), "# model\n").unwrap();
    root
}

fn helper(id: &str, path: &str, binding: &str) -> Value {
    json!({"id":id,"artifactKind":"src","template":"helper.py","outputPath":path,"binding":{"type":binding}})
}

fn replacement(id: &str, parent: &str, path: &str, binding: &str) -> Value {
    let mut entry = helper(id, path, binding);
    entry["overrides"] = json!(parent);
    entry
}

fn custom_client(outputs: Value) -> Value {
    json!({"python":{"enableExternalTemplates":true,"openTelemetry":{"enabled":true},"http":{
        "namespacePackages":true,"client":{"additionalTemplatesDirectory":"extra/"},"outputs":outputs
    }}})
}

#[test]
fn overrides_inherit_the_original_target_and_model_helpers_use_deck_relative_paths() {
    let mut model = helper("modelHelper", "model.py", "service");
    model["template"] = json!("models/helper.py");
    let mut init = helper(
        "helperInit",
        "{{smithyNamespaceDir}}/{{serviceModuleName}}/helpers/__init__.py",
        "service",
    );
    init["template"] = json!("models/init.askama");
    let root = extra_deck(json!([
        helper("base", "base.py", "once"),
        replacement("variant", "base", "variant.py", "service"),
        replacement("replacement", "variant", "replacement.py", "service"),
        replacement("init", "python.http.models.init", "init.py", "service"),
        replacement("initializer", "init", "initializer.py", "service"),
        helper("index", "index.py", "operation"),
        replacement("entries", "index", "entries/{{modelFileName}}", "model"),
        helper("clientHelper", "client.py", "service"),
        model,
        init
    ]));
    fs::write(
        root.path().join("extra/models/init.askama"),
        "# helper for {{ service.name }}\n",
    )
    .unwrap();
    let run = |outputs| generate(&catalog(), &custom_client(outputs), root.path()).unwrap();
    let all = run(combined());
    let split = run(json!([
        {"targets":["client"],"sourceOutputDir":"client"},
        {"targets":["runtime"],"sourceOutputDir":"runtime"},
        {"targets":["models"],"sourceOutputDir":"models"}
    ]));
    assert_eq!(source(&split, "runtime/replacement.py"), "# client\n");
    assert_eq!(source(&split, "client/client.py"), "# client\n");
    assert_eq!(source(&split, "models/model.py"), "# model\n");
    contains(
        &split,
        "models/catalog/catalog/helpers/__init__.py",
        "# helper for Catalog",
    );
    for name in [
        "base.py",
        "variant.py",
        "init.py",
        "initializer.py",
        "index.py",
    ] {
        assert!(
            !all.artifacts.contains_key(&Path::new("all").join(name)),
            "{name}"
        );
    }
    assert_same_files(joined(&split), joined(&all));
    let tagged = run(json!([{"targets":["client"],"tags":["write"],"sourceOutputDir":"out"}]));
    let entries: BTreeSet<_> = tagged
        .artifacts
        .keys()
        .filter_map(|p| p.strip_prefix("out/entries").ok())
        .collect();
    assert_eq!(
        entries,
        BTreeSet::from([Path::new("item.py"), Path::new("write_input.py")])
    );
}

fn assert_deck_error(root: &Path, outputs: Value, expected: &[&str]) {
    let result = generate(&catalog(), &custom_client(outputs.clone()), root);
    let error = result
        .err()
        .unwrap_or_else(|| panic!("accepted invalid deck for {outputs}"));
    let message = error.message.to_lowercase();
    for fragment in expected {
        assert!(
            message.contains(fragment),
            "{outputs}: expected {fragment:?} in {error}"
        );
    }
}

#[test]
fn invalid_overrides_and_duplicate_telemetry_ids_are_checked_before_target_selection() {
    for (entry, expected) in [
        (
            helper("python.telemetry.core", "copy.py", "service"),
            ["duplicate", "python.telemetry.core"],
        ),
        (
            replacement("variant", "missing", "copy.py", "service"),
            ["override", "missing"],
        ),
        (
            replacement("variant", "variant", "copy.py", "service"),
            ["override", "variant"],
        ),
    ] {
        let root = extra_deck(json!([entry]));
        for outputs in [
            combined(),
            json!([{"sourceOutputDir":"models","targets":["models"]}]),
            json!([{"sourceOutputDir":"client","targets":["client"]},{"sourceOutputDir":"runtime","targets":["runtime"]}]),
        ] {
            assert_deck_error(root.path(), outputs, &expected);
        }
    }
}

fn invalid_operation_filter() -> Value {
    let mut entry = helper("index", "index.py", "operation");
    entry["binding"]["filters"] = json!([{"kind":"structure"}]);
    entry
}

#[test]
fn invalid_operation_filters_fail_for_combined_and_models_only_outputs() {
    let root = extra_deck(json!([invalid_operation_filter()]));
    for outputs in [
        combined(),
        json!([{"targets":["models"],"sourceOutputDir":"models"}]),
    ] {
        assert_deck_error(root.path(), outputs, &["operation", "filter"]);
    }
}

#[test]
fn tag_misses_still_validate_the_composed_deck() {
    let root = extra_deck(json!([invalid_operation_filter()]));
    for outputs in [
        json!([{"tags":["missing"],"sourceOutputDir":"out","testOutputDir":"tests"}]),
        json!([{"targets":["client"],"tags":["missing"],"sourceOutputDir":"out"}]),
    ] {
        assert_deck_error(root.path(), outputs, &["operation", "filter"]);
    }
}

#[test]
fn a_replaced_operation_filter_does_not_invalidate_the_effective_deck() {
    let root = extra_deck(json!([
        invalid_operation_filter(),
        replacement("entries", "index", "entries/{{modelFileName}}", "model")
    ]));
    let config =
        custom_client(json!([{"targets":["client"],"tags":["write"],"sourceOutputDir":"out"}]));
    let result = generate(&catalog(), &config, root.path()).unwrap();
    assert_eq!(source(&result, "out/entries/item.py"), "# client\n");
}

#[test]
fn runtime_auth_override_is_checked_against_selected_operations_across_outputs() {
    let path = "smithplates/codegen/http/server_auth.py";
    let root = extra_deck(json!([replacement(
        "custom.auth",
        "python.http.server.auth",
        path,
        "once"
    )]));
    let mut model = catalog();
    model["shapes"]["catalog#Catalog"]["traits"]["smithy.api#httpBearerAuth"] = json!({});
    let run = |outputs: Value| {
        let config = json!({"python":{"enableExternalTemplates":true,"http":{
            "server":{"additionalTemplatesDirectory":root.path().join("extra")},"outputs":outputs
        }}});
        generate(&model, &config, root.path())
    };
    let runtime = json!({"targets":["runtime"],"tags":["read"],"sourceOutputDir":"runtime"});
    let files = run(json!([runtime])).unwrap();
    assert_eq!(source(&files, &format!("runtime/{path}")), "# client\n");
    for outputs in [
        combined(),
        json!([{"targets":["server","models"],"tags":["write"],"sourceOutputDir":"server"},runtime]),
    ] {
        let err = run(outputs).expect_err("accepted an auth override on a protected operation");
        assert!(
            err.message.contains("authenticated REST operation 'Put'"),
            "{err}"
        );
    }
}

#[test]
fn auth_validation_resolves_relative_overrides_from_the_supplied_root() {
    let root = extra_deck(json!([replacement(
        "custom.auth",
        "python.http.server.auth",
        "smithplates/codegen/http/server_auth.py",
        "once"
    )]));
    let mut model = catalog();
    model["shapes"]["catalog#Catalog"]["traits"]["smithy.api#httpBearerAuth"] = json!({});
    let config = json!({"python":{"enableExternalTemplates":true,"http":{
        "server":{"additionalTemplatesDirectory":"extra"},
        "outputs":[{"targets":["runtime"],"tags":["read"],"sourceOutputDir":"runtime"}]
    }}});
    let out = generate(&model, &config, root.path()).unwrap();
    assert_eq!(
        source(&out, "runtime/smithplates/codegen/http/server_auth.py"),
        "# client\n"
    );
}
