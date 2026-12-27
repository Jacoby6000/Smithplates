use serde_json::{Value, json};
use smithplates::generate;
use std::path::Path;

fn settings() -> Value {
    json!({"java":{"sql":{"outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}}})
}

fn model() -> Value {
    json!({"smithy":"2.0","shapes":{
        "example#Item":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},"members":{
            "id":{"target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
            "class":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlAutoUuid":{}}},
            "data":{"target":"smithy.api#Document"}
        }}
    }})
}

fn reject(model: &Value, settings: &Value, reason: &str) {
    let err = generate(model, settings, Path::new(".")).unwrap_err();
    assert!(err.message.contains(reason), "{err}");
}

#[test]
fn dialect_free_table_without_a_service_uses_entry_package_and_escapes_literals() {
    let mut config = settings();
    let sql = &mut config["java"]["sql"];
    sql["templateDirectory"] = "classpath:java/src/db/".into();
    sql["packageName"] = "other".into();
    sql["outputs"][0]["packageName"] = "com.example".into();
    let mut model = model();
    model["shapes"]["example#Item"]["members"]["data"]["traits"] =
        json!({"smithplates.codegen.sql#sqlColumn":{"name":"a\"\\b\nc"}});
    let result = generate(&model, &config, Path::new(".")).unwrap();
    assert_eq!(result.artifacts.len(), 1);
    let src =
        std::str::from_utf8(&result.artifacts[Path::new("src/com/example/Item.java")]).unwrap();
    for expected in [
        "package com.example;",
        "private java.lang.Long id;",
        "this.class_ = java.util.UUID.randomUUID();",
        r#"name = "a\"\\b\nc", nullable = true, columnDefinition = "text""#,
    ] {
        assert!(src.contains(expected), "{src}");
    }
}

#[test]
fn service_selection_gates_entries_but_does_not_limit_the_schema() {
    let mut model = model();
    model["shapes"]["example#Db"] = json!({"type":"service","version":"1",
        "operations":[{"target":"example#Read"}],"traits":{"smithplates.codegen.sql#sqlService":{}}});
    model["shapes"]["example#Read"] =
        json!({"type":"operation","output":{"target":"example#Result"}});
    model["shapes"]["example#Result"] = json!({"type":"structure"});
    let mut config = settings();
    config["java"]["sql"]["outputs"][0]["services"] = json!(["Db"]);
    let result = generate(&model, &config, Path::new(".")).unwrap();
    assert_eq!(result.artifacts.len(), 1);
    assert!(
        result
            .artifacts
            .contains_key(Path::new("src/generated/example/Item.java"))
    );
    config["java"]["sql"]["outputs"][0]["services"] = json!(["Other"]);
    let result = generate(&model, &config, Path::new(".")).unwrap();
    assert!(result.artifacts.is_empty());
    assert_eq!(result.warnings.len(), 1);
}

#[test]
fn invalid_packages_decks_and_unsupported_targets_fail() {
    let mut config = settings();
    config["java"]["sql"]["packageName"] = "app.class".into();
    reject(&model(), &config, "invalid Java package");
    config["java"]["sql"]["templateDirectory"] = "classpath:java/missing".into();
    reject(&model(), &config, "missing codegen output deck");
    let client =
        json!({"java":{"http":{"client":{},"outputs":settings()["java"]["sql"]["outputs"]}}});
    reject(&model(), &client, "missing codegen output deck");
}

#[test]
fn a_service_template_cannot_silently_replace_the_entity_job() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = settings();
    config["java"]["enableExternalTemplates"] = true.into();
    config["java"]["sql"]["additionalTemplatesDirectory"] = ".".into();
    let deck = json!({"shared":[{
        "id":"replacement", "overrides":"java.sql.entity", "artifactKind":"src",
        "template":"entity.txt", "binding":{"type":"model"},
        "outputPath":"{{packageDir}}/{{modelFileName}}"
    }]});
    std::fs::write(dir.path().join("outputs.json"), deck.to_string()).unwrap();
    std::fs::write(dir.path().join("entity.txt"), "replacement").unwrap();
    let error = generate(&model(), &config, dir.path()).unwrap_err();
    assert!(
        error
            .message
            .contains("overriding java.sql.entity is unsupported"),
        "{error}"
    );
}

#[test]
fn reject_class_names_that_are_also_package_prefixes() {
    let mut model = model();
    model["shapes"]["example.Item.nested#Part"] = model["shapes"]["example#Item"].clone();
    model["shapes"]["example.Item.nested#Part"]["traits"]["smithplates.codegen.sql#sqlTable"]["name"] =
        "parts".into();
    reject(
        &model,
        &settings(),
        "Java class conflicts with package generated.example.Item",
    );
}

#[test]
fn reject_ambiguous_fields_invalid_joins_and_nonportable_generated_keys() {
    for (key, traits, error) in [
        ("ID", json!({}), "duplicate Java field"),
        (
            "other",
            json!({"smithplates.codegen.sql#sqlColumn":{"name":"data"}}),
            "duplicate column",
        ),
        (
            "other",
            json!({"smithplates.codegen.sql#sqlForeignKey":{"references":"example#Item","column":"data"}}),
            "single primary or unique",
        ),
        (
            "other",
            json!({"smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlAutoUuid":{}}),
            "single primary key",
        ),
        (
            "other",
            json!({"smithplates.codegen.sql#sqlCreatedTimestamp":{}}),
            "invalid generated type",
        ),
        (
            "other",
            json!({"smithplates.codegen.sql#sqlVarchar":{"maxLength":0}}),
            "positive varchar length",
        ),
    ] {
        let mut model = model();
        model["shapes"]["example#Item"]["members"][key] =
            json!({"target":"smithy.api#String","traits":traits});
        reject(&model, &settings(), error);
    }
}
