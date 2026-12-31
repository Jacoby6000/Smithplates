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
fn migration_baselines_use_the_same_supplemental_checks_as_current_models() {
    let dir = tempfile::tempdir().unwrap();
    let mut old = model();
    old["shapes"]["example#Item"]["traits"]["smithplates.codegen.http#httpProblem"] =
        json!({"title":""});
    std::fs::write(dir.path().join("old.json"), old.to_string()).unwrap();
    let config = json!({"python":{"sql":{
        "outputs":[{"sourceOutputDir":"py","testOutputDir":"tests"}],
        "sqlite":{"enable":true,"migrationLocation":"db"},
        "migrationDiff":{"baseline":"old.json","version":2,"outputDirectory":"changes"}
    }}});
    let current = generate(&old, &config, dir.path()).unwrap_err();
    let baseline = generate(&model(), &config, dir.path()).unwrap_err();
    assert!(
        current
            .message
            .contains("httpProblem.title must not be empty")
    );
    assert_eq!(baseline.stage, "generation");
    assert_eq!(
        baseline.message,
        format!(
            "python.sql.migrationDiff baseline \"old.json\": {}",
            current.message
        )
    );
}

#[test]
fn java_and_python_share_snapshots_without_changing_forward_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let old = model();
    std::fs::write(dir.path().join("old.json"), old.to_string()).unwrap();
    let mut current = old;
    current["shapes"]["example#Item"]["members"]["label"] = json!({
        "target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlIndex":{}}
    });
    current["shapes"]["example#Item"]["members"]["token"] = json!({
        "target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUuid":{}}
    });
    current["shapes"]["smithplates.codegen.sql#DerivedStruct"] = json!({"type":"structure"});
    current["shapes"]["example#Get"] = json!({
        "type":"operation", "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
        "output":{"target":"example#Item"},
        "traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"example#Item"}}
    });
    current["shapes"]["example#Store"] = json!({
        "type":"service","version":"1","operations":[{"target":"example#Get"}],
        "traits":{"smithplates.codegen.sql#sqlService":{}}
    });
    let mut config = settings();
    let postgres = json!({"enable":true,"migrationLocation":"db"});
    let sqlite = json!({"enable":true,"migrationLocation":"sqlite"});
    config["java"]["sql"]["postgres"] = postgres.clone();
    config["java"]["sql"]["sqlite"] = sqlite.clone();
    let java = generate(&current, &config, dir.path()).unwrap();
    let mut python = json!({"python":{"sql":{
        "outputs":[{"sourceOutputDir":"py","testOutputDir":"tests"}],
        "postgres":postgres,
        "sqlite":sqlite,
        "migrationEngine":{"enabled":true},
        "migrationDiff":{"baseline":"old.json","version":2,"outputDirectory":"changes"}
    }}});
    let migrations = generate(&current, &python, dir.path()).unwrap();
    python["java"] = config["java"].clone();
    let combined = generate(&current, &python, dir.path()).unwrap();
    assert!(
        combined
            .artifacts
            .keys()
            .any(|path| path.ends_with("_migration_engine.py"))
    );
    let mut expected = migrations.artifacts;
    expected.extend(java.artifacts);
    assert_eq!(combined.artifacts, expected);
    let sql = &combined.artifacts[Path::new("changes/postgres/v0000000002_model_diff.sql")];
    let entity = &combined.artifacts[Path::new("src/generated/example/Item.java")];
    let models = &combined.artifacts[Path::new("py/example/models/store_models.py")];
    let sqlite = &combined.artifacts[Path::new("changes/sqlite/v0000000002_model_diff.sql")];
    for (bytes, expected) in [
        (sql, "ALTER TABLE items ADD COLUMN token UUID;"),
        (sqlite, "ALTER TABLE items ADD COLUMN token TEXT;"),
        (entity, "private java.util.UUID token;"),
        (models, "token: uuid.UUID | None"),
    ] {
        assert!(
            std::str::from_utf8(bytes).unwrap().contains(expected),
            "{expected}"
        );
    }
    for bytes in [sql, entity] {
        assert!(
            std::str::from_utf8(bytes)
                .unwrap()
                .contains("idx_items_label")
        );
    }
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
fn check_class_package_conflicts_across_entries_sharing_a_source_root() {
    let mut config = settings();
    let outputs = &mut config["java"]["sql"]["outputs"];
    *outputs = json!([
        {"sourceOutputDir":"src","testOutputDir":"tests","packageName":"app"},
        {"sourceOutputDir":"src/","testOutputDir":"tests","packageName":"app.Item"}
    ]);
    reject(
        &model(),
        &config,
        "Java class conflicts with package app.Item",
    );
    config["java"]["sql"]["outputs"]
        .as_array_mut()
        .unwrap()
        .reverse();
    reject(
        &model(),
        &config,
        "Java class conflicts with package app.Item",
    );
    config["java"]["sql"]["outputs"][0]["sourceOutputDir"] = "separate".into();
    generate(&model(), &config, Path::new(".")).unwrap();
}

#[test]
fn self_references_use_simple_names_and_cross_namespace_joins_use_imports() {
    let mut config = settings();
    config["java"]["sql"]["rootNamespace"] = "Item".into();
    let mut model = model();
    model["shapes"]["example#Item"]["members"]["parent"] = json!({
        "target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"example#Item"}}
    });
    let result = generate(&model, &config, Path::new(".")).unwrap();
    let src =
        std::str::from_utf8(&result.artifacts[Path::new("src/Item/example/Item.java")]).unwrap();
    assert!(src.contains("private Item parent;"));
    model["shapes"]["other#Parent"] = model["shapes"]["example#Item"].clone();
    model["shapes"]["other#Parent"]["traits"]["smithplates.codegen.sql#sqlTable"]["name"] =
        "parents".into();
    model["shapes"]["example#Item"]["members"]["parent"]["traits"]["smithplates.codegen.sql#sqlForeignKey"]
        ["references"] = "other#Parent".into();
    for root in ["Item", "System"] {
        config["java"]["sql"]["rootNamespace"] = root.into();
        let result = generate(&model, &config, Path::new(".")).unwrap();
        let path = format!("src/{root}/example/Item.java");
        let src = std::str::from_utf8(&result.artifacts[Path::new(&path)]).unwrap();
        assert!(src.contains(&format!("import {root}.other.Parent;")));
        assert!(src.contains("private Parent parent;"));
    }
}

#[test]
fn joins_use_declared_sql_spelling_and_reject_partial_composite_targets() {
    let mut model = model();
    model["shapes"]["example#Parent"] = json!({
        "type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"parents"}},
        "members":{"parentId":{"target":"smithy.api#Long","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlUniqueIndex":{}
        }}}
    });
    model["shapes"]["example#Item"]["members"]["parent"] = json!({
        "target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlForeignKey":{
            "references":"example#Parent","column":"parentid"
        }}
    });
    let result = generate(&model, &settings(), Path::new(".")).unwrap();
    let src = std::str::from_utf8(&result.artifacts[Path::new("src/generated/example/Item.java")])
        .unwrap();
    assert!(src.contains(r#"referencedColumnName = "parentId""#));
    model["shapes"]["example#Parent"]["members"]["second"] = json!({
        "target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}
    });
    reject(&model, &settings(), "one component of the composite key");
}

#[test]
fn postgres_joins_check_resolved_storage_at_each_reference() {
    let mut config = settings();
    config["java"]["sql"]["postgres"] = json!({"enable":true,"migrationLocation":"db"});
    let mut model = model();
    model["shapes"]["example#Parent"] = json!({
        "type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"parents"}},
        "members":{"parentId":{"target":"smithy.api#String","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlAutoUuid":{}
        }}}
    });
    model["shapes"]["example#Item"]["members"]["id"] = json!({
        "target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{},
            "smithplates.codegen.sql#sqlForeignKey":{"references":"example#Parent","column":"parentid"}}
    });
    reject(
        &model,
        &config,
        "example#Item$id: PostgreSQL foreign key type differs from example#Parent$parentId",
    );
    model["shapes"]["example#Item"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlForeignKey"]
        ["column"] = "parentId".into();
    generate(&model, &config, Path::new(".")).unwrap();
    model["shapes"]["example#Note"] = json!({
        "type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"notes"}},
        "members":{"id":{"target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
            "item":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"example#Item"}}}}
    });
    let inherited = generate(&model, &config, Path::new(".")).unwrap();
    let ddl = &inherited.artifacts[Path::new("db/v1_initial_schema.sql")];
    assert!(
        std::str::from_utf8(ddl)
            .unwrap()
            .contains("item UUID /* FK -> items (id) */")
    );
    // JPA maps the association to the entity in either Smithy representation.
    let mut association = model.clone();
    association["shapes"]["example#Note"]["members"]["item"]["target"] = "example#Item".into();
    assert_eq!(
        inherited,
        generate(&association, &config, Path::new(".")).unwrap()
    );
    model["shapes"]["example#Item"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlUuid"] =
        json!({});
    assert_eq!(
        inherited,
        generate(&model, &config, Path::new(".")).unwrap()
    );
    model["shapes"]["example#Note"]["members"]["item"]["traits"]["smithplates.codegen.sql#sqlForeignKey"]
        ["column"] = "ID".into();
    reject(
        &model,
        &config,
        "example#Note$item: PostgreSQL foreign key type differs from example#Item$id",
    );
}

#[test]
fn jpql_reserved_names_and_string_enum_ids_keep_their_sql_mapping() {
    let mut model = model();
    let shapes = model["shapes"].as_object_mut().unwrap();
    let mut order = shapes.remove("example#Item").unwrap();
    order["members"]["id"]["target"] = "example#Code".into();
    shapes.insert("example#Order".into(), order);
    shapes.insert(
        "example#Code".into(),
        json!({
            "type":"enum","members":{"NEW":{"target":"smithy.api#Unit",
                "traits":{"smithy.api#enumValue":"new-order"}}}
        }),
    );
    let mut config = settings();
    config["java"]["sql"]["postgres"] = json!({"enable":true,"migrationLocation":"db"});
    let out = generate(&model, &config, Path::new(".")).unwrap();
    let src =
        std::str::from_utf8(&out.artifacts[Path::new("src/generated/example/Order.java")]).unwrap();
    assert!(src.contains(r#"@jakarta.persistence.Entity(name = "Order_")"#));
    assert!(src.contains(r#"@jakarta.persistence.Table(name = "items")"#));
    assert!(src.contains(r#"columnDefinition = "example_code""#));
    assert!(src.contains("private java.lang.String id;"));
    assert!(!src.contains("Enumerated"));
}

#[test]
fn timestamp_keys_require_a_portable_type_and_consistent_equality() {
    let mut model = model();
    model["shapes"]["example#Item"]["members"]["id"]["target"] = "smithy.api#Timestamp".into();
    reject(&model, &settings(), "unsupported JPA key");
    model["shapes"]["example#Item"]["members"]["id"]["traits"]["smithy.api#timestampFormat"] =
        "epoch-seconds".into();
    generate(&model, &settings(), Path::new(".")).unwrap();
    model["shapes"]["example#Item"]["members"]["other"] = json!({
        "target":"smithy.api#Long","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}
    });
    reject(&model, &settings(), "unsupported JPA key");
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
        ("ID", json!({}), "duplicate column"),
        (
            "ID",
            json!({"smithplates.codegen.sql#sqlColumn":{"name":"second_id"}}),
            "duplicate Java field",
        ),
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
