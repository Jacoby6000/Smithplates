use super::{fk, id, model, table};
use crate::{Generation, generate};
use serde_json::{Value, json};
use std::{fs, path::Path};

const TRAIT: &str = "smithplates.codegen.sql#sqlManualMigration";
const SQLITE: &str = "changes/sqlite/v0000000002_model_diff.sql";
const POSTGRES: &str = "changes/postgres/v0000000002_model_diff.sql";

fn settings() -> Value {
    json!({"python":{"sql":{
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}],
        "sqlite":{"enable":true,"migrationLocation":"schema/sqlite"},
        "postgres":{"enable":true,"migrationLocation":"schema/postgres"},
        "migrationDiff":{"baseline":"old.json","outputDirectory":"changes","version":2}
    }}})
}

fn baseline() -> Value {
    // Projected ASTs normally omit prelude shapes.
    json!({"smithy":"2.0","shapes":{
        "app#Item":table("items", json!({"id":id(),"label":{"target":"smithy.api#String"}}))
    }})
}

fn run(old: &Value, current: &Value, config: &Value) -> Result<Generation, String> {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("old.json"), old.to_string()).unwrap();
    generate(current, config, root.path()).map_err(|e| e.to_string())
}

fn text<'a>(files: &'a Generation, name: &str) -> &'a str {
    std::str::from_utf8(&files.artifacts[Path::new(name)]).unwrap()
}

#[test]
fn forward_sql_reuses_types_and_orders_columns_indexes_tables_and_constraints() {
    let old = baseline();
    let mut current = old.clone();
    let shapes = &mut current["shapes"];
    shapes["app#Code"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlVarchar":{"maxLength":5}}});
    shapes["app#Item"]["members"]["code"] = json!({"target":"app#Code","traits":{
        "smithplates.codegen.sql#sqlColumn":{"name":"item_code"},
        "smithplates.codegen.sql#sqlUniqueIndex":{}
    }});
    shapes["app#Item"]["members"]["label"]["traits"] =
        json!({"smithplates.codegen.sql#sqlIndex":{"name":"by_label"}});
    shapes["app#Child"] = table("children", json!({"id":id(), "parent":fk("app#Parent")}));
    shapes["app#Parent"] = table("parents", json!({"id":id(), "item":fk("app#Item")}));
    let files = run(&old, &current, &settings()).unwrap();
    assert_eq!(files, run(&old, &current, &settings()).unwrap());
    assert_eq!(files.artifacts.len(), 4);
    for (path, ty) in [
        (SQLITE, "TEXT CHECK(length(item_code) <= 5)"),
        (POSTGRES, "VARCHAR(5)"),
    ] {
        let script = text(&files, path);
        assert!(!script.contains("CREATE TABLE items"));
        assert!(script.contains(&format!("ALTER TABLE items ADD COLUMN item_code {ty};")));
        assert!(script.contains("CREATE INDEX by_label ON items (label);"));
        let mut rest = script;
        for fragment in [
            "ADD COLUMN",
            "CREATE UNIQUE INDEX uidx_items_item_code ON items (item_code);",
            "CREATE TABLE parents",
            "CREATE TABLE children",
            "FOREIGN KEY (parent) REFERENCES parents (id)",
        ] {
            rest = rest
                .split_once(fragment)
                .unwrap_or_else(|| panic!("missing {fragment} in {rest}"))
                .1;
        }
        assert_eq!(script.contains("ALTER TABLE children"), path == POSTGRES);
    }
    let mut disabled = settings();
    disabled["python"]["sql"]
        .as_object_mut()
        .unwrap()
        .remove("migrationDiff");
    let snapshots = run(&old, &current, &disabled).unwrap();
    assert_eq!(snapshots.artifacts.len(), 2);
    for (path, data) in snapshots.artifacts {
        assert_eq!(files.artifacts[&path], data);
    }
}

#[test]
fn create_only_new_postgres_enum_types_and_reject_changes_to_existing_values() {
    let mut old = baseline();
    old["shapes"]["app#Color"] =
        json!({"type":"enum","members":{"RED":{"target":"smithy.api#Unit"}}});
    old["shapes"]["app#Item"]["members"]["color"] = json!({"target":"app#Color"});
    let mut current = old.clone();
    current["shapes"]["app#Size"] =
        json!({"type":"enum","members":{"S":{"target":"smithy.api#Unit"}}});
    current["shapes"]["app#Item"]["members"]["size"] = json!({"target":"app#Size"});
    current["shapes"]["app#Item"]["members"]["accent"] = json!({"target":"app#Color"});
    let files = run(&old, &current, &settings()).unwrap();
    assert!(text(&files, SQLITE).contains("size TEXT CHECK(size IN ('S'))"));
    let pg = text(&files, POSTGRES);
    assert!(pg.starts_with("-- app#Size\nCREATE TYPE app_size AS ENUM ('S');"));
    assert_eq!(pg.matches("CREATE TYPE").count(), 1);
    current["shapes"]["app#Color"]["members"]["BLUE"] = json!({"target":"smithy.api#Unit"});
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Item$color: column type or enum changed"),
        "{err}"
    );
}

#[test]
fn fail_closed_for_both_dialects_with_shape_and_remediation() {
    let old = baseline();
    for (replacement, reason) in [
        (json!({"target":"smithy.api#Long"}), "column type"),
        (
            json!({"target":"smithy.api#String","traits":{"smithy.api#required":{}}}),
            "nullability",
        ),
        (
            json!({"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlColumn":{"name":"title"}}}),
            "column rename",
        ),
        (
            json!({"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUniqueIndex":{}}}),
            "duplicates",
        ),
        (fk("app#Item"), "foreign key"),
        (id(), "primary key"),
    ] {
        let mut current = old.clone();
        current["shapes"]["app#Item"]["members"]["label"] = replacement;
        let err = run(&old, &current, &settings()).unwrap_err();
        for want in [
            "app#Item$label",
            reason,
            "sqlite:",
            "postgres:",
            "@sqlManualMigration",
            "version 2",
        ] {
            assert!(err.contains(want), "missing {want} in {err}");
        }
    }
    let mut current = old.clone();
    current["shapes"]["app#Item"]["members"] = json!({"id":id(), "title":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}});
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Item$label: dropping") && err.contains("app#Item$title: adding"),
        "{err}"
    );
    let err = run(&old, &model(json!({})), &settings()).unwrap_err();
    assert!(err.contains("app#Item: dropping a table"), "{err}");
}

#[test]
fn manual_actions_are_scoped_to_revision_tables_and_dialect() {
    let old = baseline();
    let mut current = model(json!({"app#Retire":{"type":"structure","traits":{TRAIT:{
        "version":2,"tables":["app#Item"],"sqlite":{"up":"DROP TABLE items;"}
    }}}}));
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(err.contains("postgres: app#Item"), "{err}");
    current["shapes"]["app#Retire"]["traits"][TRAIT]["postgres"] =
        json!({"performed":"Archived and dropped items."});
    let files = run(&old, &current, &settings()).unwrap();
    assert_eq!(files.artifacts.len(), 1);
    assert_eq!(text(&files, SQLITE), "DROP TABLE items;");
    current["shapes"]["app#Extra"] = table("extras", json!({"id":id()}));
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("changed table IDs") && err.contains("app#Extra"),
        "{err}"
    );
    current["shapes"]["app#Retire"]["traits"][TRAIT]["version"] = json!(3);
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("dropping a table")
    );
}

#[test]
fn explicit_rename_replaces_the_entire_script_and_cannot_be_reused() {
    let mut old = baseline();
    let mut current = old.clone();
    let table = &mut current["shapes"]["app#Item"];
    table["members"]["label"]["traits"] =
        json!({"smithplates.codegen.sql#sqlColumn":{"name":"title"}});
    table["members"]["notes"] = json!({"target":"smithy.api#String"});
    let script =
        "ALTER TABLE items RENAME COLUMN label TO title;\nALTER TABLE items ADD COLUMN notes TEXT;";
    table["traits"][TRAIT] = json!({
        "version":2, "tables":["app#Item"],"sqlite":{"up":script},"postgres":{"up":script}
    });
    let files = run(&old, &current, &settings()).unwrap();
    for path in [SQLITE, POSTGRES] {
        assert_eq!(text(&files, path), script);
    }
    old["shapes"]["app#Item"]["traits"][TRAIT] =
        current["shapes"]["app#Item"]["traits"][TRAIT].clone();
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("already exists")
    );
}

#[test]
fn reject_ambiguous_or_invalid_new_column_names() {
    let old = baseline();
    for name in ["LABEL", "bad name"] {
        let mut current = old.clone();
        current["shapes"]["app#Item"]["members"]["other"] = json!({
            "target":"smithy.api#String", "traits":{"smithplates.codegen.sql#sqlColumn":{"name":name}}
        });
        let err = run(&old, &current, &settings()).unwrap_err();
        assert!(
            err.contains("app#Item$other") && err.contains(name),
            "{err}"
        );
    }
}

#[test]
fn json_reader_changes_require_a_recipe_even_with_unchanged_storage() {
    let mut old = baseline();
    old["shapes"]["app#Data"] = json!({"type":"list","member":{"target":"app#Entry"}});
    old["shapes"]["app#Entry"] =
        json!({"type":"structure","members":{"name":{"target":"smithy.api#String"}}});
    old["shapes"]["app#Item"]["members"]["data"] =
        json!({"target":"app#Data","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    let mut current = old.clone();
    current["shapes"]["app#Entry"]["traits"] = json!({"smithy.api#documentation":"Entry"});
    assert_eq!(run(&old, &current, &settings()).unwrap().artifacts.len(), 2);
    current["shapes"]["app#Entry"]["members"]["name"]["traits"] =
        json!({"smithplates.codegen.sql#sqlUuid":{}});
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("app#Item$data: persisted JSON")
    );
    current["shapes"]["app#Entry"]["members"]["name"]["traits"] = json!({"smithy.api#required":{}});
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("app#Item$data: persisted JSON")
    );
    current["shapes"]["app#Data"] =
        json!({"type":"map","key":{"target":"smithy.api#String"},"value":{"target":"app#Entry"}});
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("app#Item$data: persisted JSON")
    );
    current["shapes"]["app#Item"]["traits"][TRAIT] = json!({
        "version":2,"tables":["app#Item"],"sqlite":{"performed":"Rewrote data as objects."},
        "postgres":{"up":"UPDATE items SET data = '{}' WHERE data IS NOT NULL;"}
    });
    assert!(text(&run(&old, &current, &settings()).unwrap(), POSTGRES).starts_with("UPDATE items"));
}

#[test]
fn union_payloads_preserve_sparse_json_until_a_reviewed_upgrade() {
    let mut old = baseline();
    old["shapes"]["app#Item"]["members"]["action"] =
        json!({"target":"app#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    old["shapes"]["app#Action"] =
        json!({"type":"union","members":{"schedule":{"target":"app#Times"}}});
    old["shapes"]["app#Times"] = json!({"type":"list","member":{"target":"smithy.api#Timestamp"}});
    let mut config = settings();
    config["python"]["sql"]["migrationEngine"] = json!({"enabled":true});
    for path in [
        "/shapes/app#Times",
        "/shapes/app#Action/members/schedule",
        "/shapes/app#Times/member",
    ] {
        let mut sparse = old.clone();
        sparse.pointer_mut(path).unwrap()["traits"] = json!({"smithy.api#sparse":{}});
        assert_eq!(run(&sparse, &sparse, &config).unwrap().artifacts.len(), 2);
        let err = run(&sparse, &old, &config).unwrap_err();
        assert!(
            err.contains("app#Item$action: persisted JSON shape changed"),
            "{err}"
        );
    }
}

#[test]
fn legacy_uuid_conflicts_keep_varchar_and_referenced_text_until_migrated() {
    const UUID: &str = "smithplates.codegen.sql#sqlUuid";
    let mut old = baseline();
    let shapes = &mut old["shapes"];
    shapes["app#Token"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlVarchar":{"maxLength":36}}});
    shapes["app#Item"]["members"]["label"] = json!({"target":"app#Token","traits":{(UUID):{}}});
    shapes["app#Item"]["members"]["id"]["target"] = "smithy.api#String".into();
    let mut item = fk("app#Item");
    item["traits"][UUID] = json!({});
    let mut label = fk("app#Item");
    label["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = "label".into();
    shapes["app#Item"]["members"]["label"]["traits"]["smithplates.codegen.sql#sqlUniqueIndex"] =
        json!({});
    shapes["app#Detail"] = table("details", json!({"id":id(),"item":item,"label":label}));

    let error = run(&baseline(), &old, &settings()).unwrap_err();
    assert!(error.contains("conflicts with @sqlVarchar"), "{error}");
    assert!(error.contains("Incompatible UUID foreign key"), "{error}");
    let mut unchanged = old.clone();
    for (table, key) in [("app#Item", "label"), ("app#Detail", "item")] {
        unchanged["shapes"][table]["members"][key]["traits"]
            .as_object_mut()
            .unwrap()
            .remove(UUID);
    }
    assert_eq!(
        run(&old, &unchanged, &settings()).unwrap().artifacts.len(),
        2
    );

    let mut current = old.clone();
    current["shapes"]["app#Token"]["traits"] = json!({});
    current["shapes"]["app#Item"]["members"]["id"]["traits"][UUID] = json!({});
    let error = run(&old, &current, &settings()).unwrap_err();
    for column in ["Item$label", "Item$id", "Detail$item", "Detail$label"] {
        assert!(
            error.contains(&format!("app#{column}: column type")),
            "{error}"
        );
    }
    let recipe = &mut current["shapes"]["app#Item"]["traits"][TRAIT];
    *recipe = json!({"version":2,"tables":["app#Item","app#Detail"],
        "sqlite":{"performed":"Rebuilt items and details with canonical UUIDs."}});
    let error = run(&old, &current, &settings()).unwrap_err();
    assert!(
        error.contains("postgres:") && error.contains("@sqlManualMigration"),
        "{error}"
    );
    let script = "CALL migrate_item_uuids();";
    current["shapes"]["app#Item"]["traits"][TRAIT]["postgres"] = json!({"up":script});
    let files = run(&old, &current, &settings()).unwrap();
    assert_eq!(text(&files, POSTGRES), script);
    assert!(!files.artifacts.contains_key(Path::new(SQLITE)));
}

#[test]
fn chained_uuid_diff_uses_the_storage_rules_that_produced_the_snapshot() {
    const PK: &str = "smithplates.codegen.sql#sqlPrimaryKey";
    const UUID: &str = "smithplates.codegen.sql#sqlUuid";
    const VARCHAR: &str = "smithplates.codegen.sql#sqlVarchar";
    let mut middle = fk("app#Root");
    middle["traits"][PK] = json!({});
    let mut leaf = fk("app#Middle");
    leaf["traits"][PK] = json!({});
    let current = model(json!({
        "app#Root":table("roots", json!({"id":{"target":"smithy.api#String","traits":{(PK):{},(UUID):{}}}})),
        "app#Middle":table("middles", json!({"id":middle})),
        "app#Leaf":table("leaves", json!({"id":leaf}))
    }));
    let mut old = current.clone();
    old["shapes"]["app#Middle"]["members"]["id"]["traits"][VARCHAR] = json!({"maxLength":32});
    let mut config = settings();
    let legacy = crate::ddl::Schema::extract_for(&old, crate::ddl::schema::Revision::Legacy)
        .unwrap()
        .migrations(&config["python"]["sql"])
        .unwrap();
    assert!(
        legacy[0]
            .1
            .contains("CREATE TABLE leaves (\n    id TEXT NOT NULL CHECK(length(id) <= 32)")
    );
    assert!(
        legacy[1]
            .1
            .contains("CREATE TABLE leaves (\n    id VARCHAR(32)")
    );
    assert!(legacy[1].1.contains("CREATE TABLE middles (\n    id UUID"));

    let error = run(&old, &current, &config).unwrap_err();
    for dialect in ["sqlite", "postgres"] {
        assert!(
            error.contains(&format!("{dialect}: app#Leaf$id: column type")),
            "{error}"
        );
    }
    let mut reviewed = current.clone();
    reviewed["shapes"]["app#Leaf"]["traits"][TRAIT] = json!({
        "version":2,"tables":["app#Leaf"],
        "sqlite":{"performed":"Rebuilt leaves without the length check."},
        "postgres":{"up":"ALTER TABLE leaves ALTER COLUMN id TYPE UUID USING id::uuid;"}
    });
    let files = run(&old, &reviewed, &config).unwrap();
    assert!(!files.artifacts.contains_key(Path::new(SQLITE)));
    assert!(text(&files, POSTGRES).contains("TYPE UUID USING id::uuid"));

    // Even without a length trait, legacy Leaf used TEXT. A current snapshot
    // of the very same AST already uses UUID.
    config["python"]["sql"]["migrationDiff"]["baselineStorage"] = "legacy".into();
    assert!(
        run(&current, &current, &config)
            .unwrap_err()
            .contains("app#Leaf$id: column type")
    );
    config["python"]["sql"]["migrationDiff"]["baselineStorage"] = "current".into();
    for baseline in [&old, &current] {
        let files = run(baseline, &current, &config).unwrap();
        assert_eq!(files.artifacts.len(), 2);
        assert!(!text(&files, "schema/sqlite/v1_initial_schema.sql").contains("CHECK(length"));
        assert!(
            text(&files, "schema/postgres/v1_initial_schema.sql")
                .contains("CREATE TABLE leaves (\n    id UUID")
        );
    }
    let mut text_root = current.clone();
    text_root["shapes"]["app#Root"]["members"]["id"]["traits"] = json!({(PK):{}});
    let error = run(&current, &text_root, &config).unwrap_err();
    assert!(error.contains("app#Leaf$id: column type"), "{error}");
    let error = run(&current, &text_root, &settings()).unwrap_err();
    assert!(
        error.contains("app#Middle$id") && !error.contains("app#Leaf"),
        "{error}"
    );
}

#[test]
fn reject_chained_foreign_keys_with_incompatible_postgres_storage() {
    let mut old = baseline();
    old["shapes"]["app#Item"]["members"]["id"] = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlAutoUuid":{}
    }});
    let mut key = fk("app#Item");
    key["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
    old["shapes"]["app#Detail"] = table("details", json!({"id":key}));
    let mut current = old.clone();
    current["shapes"]["app#Note"] = table("notes", json!({"id":id(),"detail":fk("app#Detail")}));
    let files = run(&old, &current, &settings()).unwrap();
    assert!(text(&files, POSTGRES).contains("detail UUID"));
    // A case-only column match keeps the source's TEXT storage.
    current["shapes"]["app#Note"]["members"]["detail"]["traits"]["smithplates.codegen.sql#sqlForeignKey"]
        ["column"] = "ID".into();
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Note$detail") && err.contains("app#Detail$id"),
        "{err}"
    );
    current["shapes"]["app#Note"]["members"]["detail"]["traits"]["smithplates.codegen.sql#sqlForeignKey"]
        ["column"] = "id".into();
    let files = run(&old, &current, &settings()).unwrap();
    assert!(text(&files, POSTGRES).contains("detail UUID"));
}

#[test]
fn inherited_storage_does_not_hide_source_enum_changes() {
    let mut old = baseline();
    old["shapes"]["app#Status"] = json!({"type":"enum","members":{
        "OLD":{"target":"smithy.api#Unit"}, "NEW":{"target":"smithy.api#Unit"}
    }});
    old["shapes"]["app#Codes"] = table(
        "codes",
        json!({"code":{
            "target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}
        }}),
    );
    let mut status = fk("app#Codes");
    status["target"] = json!("app#Status");
    old["shapes"]["app#Item"]["members"]["status"] = status;
    let mut current = old.clone();
    current["shapes"]["app#Status"]["members"]
        .as_object_mut()
        .unwrap()
        .remove("OLD");
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Item$status: foreign key member type or enum"),
        "{err}"
    );
}

#[test]
fn postgres_enum_labels_have_a_byte_limit() {
    let old = baseline();
    let mut current = old.clone();
    current["shapes"]["app#Status"] = json!({"type":"enum","members":{
        "LONG":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"é".repeat(32)}}
    }});
    current["shapes"]["app#Item"]["members"]["status"] = json!({"target":"app#Status"});
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Status") && err.contains("63 bytes"),
        "{err}"
    );
    let mut sqlite = settings();
    sqlite["python"]["sql"]["postgres"]["enable"] = json!(false);
    assert!(text(&run(&old, &current, &sqlite).unwrap(), SQLITE).contains("CHECK(status IN"));
}

#[test]
fn detect_managed_timestamp_and_inherited_foreign_key_reader_changes() {
    let mut old = baseline();
    old["shapes"]["app#Moment"] = json!({"type":"timestamp"});
    old["shapes"]["app#Events"] = table(
        "events",
        json!({"time":{
            "target":"smithy.api#Timestamp","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}
        }}),
    );
    old["shapes"]["app#Item"]["members"]["event"] = json!({
        "target":"app#Moment","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"app#Events"}}
    });
    old["shapes"]["app#Item"]["members"]["recorded"] = json!({
        "target":"smithy.api#Timestamp","traits":{"smithplates.codegen.sql#sqlCreatedTimestamp":{}}
    });
    let mut current = old.clone();
    current["shapes"]["app#Item"]["members"]["recorded"]["traits"] =
        json!({"smithplates.codegen.sql#sqlUpdatedTimestamp":{}});
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Item$recorded") && err.contains("managed timestamp"),
        "{err}"
    );
    let mut current = old.clone();
    current["shapes"]["app#Moment"]["traits"] =
        json!({"smithy.api#timestampFormat":"epoch-seconds"});
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("app#Item$event")
    );
    current["shapes"]["app#Item"]["members"]["event"]["traits"]["smithy.api#timestampFormat"] =
        json!("date-time");
    assert_eq!(run(&old, &current, &settings()).unwrap().artifacts.len(), 2);
    current["shapes"]["app#Item"]["members"]["event"]["traits"]["smithy.api#timestampFormat"] =
        json!("epoch-seconds");
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("app#Item$event")
    );
}

#[test]
fn compare_resolved_index_names_and_match_unquoted_foreign_keys() {
    let mut old = baseline();
    old["shapes"]["app#Item"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlColumn"] =
        json!({"name":"ID"});
    old["shapes"]["app#Item"]["members"]["label"]["traits"] =
        json!({"smithplates.codegen.sql#sqlIndex":{}});
    let mut current = old.clone();
    current["shapes"]["app#Item"]["members"]["label"]["traits"]["smithplates.codegen.sql#sqlIndex"] =
        json!({"name":"idx_items_label"});
    assert_eq!(run(&old, &current, &settings()).unwrap().artifacts.len(), 2);
    let mut parent = fk("app#Item");
    parent["target"] = json!("smithy.api#Integer");
    parent["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = json!("id");
    current["shapes"]["app#Child"] = table("children", json!({"id":id(),"parent":parent}));
    let files = run(&old, &current, &settings()).unwrap();
    for path in [SQLITE, POSTGRES] {
        let sql = text(&files, path);
        assert!(
            sql.contains("parent INTEGER") && sql.contains("REFERENCES items (id)"),
            "{sql}"
        );
        assert!(!sql.contains("CREATE INDEX"));
    }
    // A case-only match historically retains the source type in snapshot DDL.
    current["shapes"]["app#Item"]["members"]["id"]["target"] = json!("smithy.api#Long");
    let snapshots = super::migrations(
        &crate::model::normalize(&current).unwrap(),
        &super::settings(),
    )
    .unwrap();
    for (_, sql) in snapshots {
        assert!(sql.contains("parent INTEGER"), "{sql}");
    }
}

#[test]
fn only_postgres_reserves_implicit_names_limits_and_enum_types() {
    let old = baseline();
    let mut sqlite = settings();
    sqlite["python"]["sql"]["postgres"]["enable"] = json!(false);
    for name in ["items_pkey".to_owned(), "x".repeat(64)] {
        let mut current = old.clone();
        current["shapes"]["app#Item"]["members"]["label"]["traits"] =
            json!({"smithplates.codegen.sql#sqlIndex":{"name":name}});
        let err = run(&old, &current, &settings()).unwrap_err();
        assert!(err.contains(&name), "{err}");
        let files = run(&old, &current, &sqlite).unwrap();
        assert!(text(&files, SQLITE).contains(&name));
    }
    let mut current = old.clone();
    current["shapes"]["app#Color"] =
        json!({"type":"enum","members":{"RED":{"target":"smithy.api#Unit"}}});
    current["shapes"]["app#Shade"] = table(
        "app_color",
        json!({"id":id(),"color":{"target":"app#Color"}}),
    );
    assert!(
        run(&old, &current, &settings())
            .unwrap_err()
            .contains("enum type app_color")
    );
    let files = run(&old, &current, &sqlite).unwrap();
    assert!(text(&files, SQLITE).contains("color TEXT CHECK(color IN ('RED'))"));
}

#[test]
fn explicit_column_reordering_requires_a_rebuild_recipe() {
    let mut old = baseline();
    old["shapes"]["app#Item"]["members"]["note"] = json!({"target":"smithy.api#String"});
    let mut current = old.clone();
    current["shapes"]["app#Item"]["members"]["label"]["traits"] = json!({
        "smithplates.codegen.sql#sqlColumnIndex":{"index":1}
    });
    let err = run(&old, &current, &settings()).unwrap_err();
    assert!(
        err.contains("app#Item$label: existing column order changed"),
        "{err}"
    );
    current["shapes"]["app#Item"]["traits"][TRAIT] = json!({
        "version":2,"tables":["app#Item"],"sqlite":{"performed":"Rebuilt items."},
        "postgres":{"performed":"Rebuilt items."}
    });
    assert_eq!(run(&old, &current, &settings()).unwrap().artifacts.len(), 2);
}

#[test]
fn other_languages_cannot_publish_snapshots_in_upgrade_directories() {
    let mut config = settings();
    config["custom"] = json!({"sql":{
        "templateDirectory":"classpath:custom/db",
        "postgres":{"enable":true,"migrationLocation":"changes/sqlite"},
        "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
    }});
    config["python"]["sql"]["postgres"]["enable"] = json!(false);
    let err = crate::settings::normalize(&config).unwrap_err();
    assert!(
        err.contains("separate from custom.sql.postgres.migrationLocation"),
        "{err}"
    );
}

#[test]
fn no_delta_for_unrelated_changes_and_no_fallback_for_bad_baseline() {
    let old = baseline();
    let mut current = old.clone();
    current["shapes"]["app#Item"]["traits"]["smithy.api#documentation"] = json!("New description");
    assert_eq!(run(&old, &current, &settings()).unwrap().artifacts.len(), 2);
    let err = run(&json!({}), &current, &settings()).unwrap_err();
    assert!(
        err.contains("baseline \"old.json\"") && err.contains("Smithy 2.0"),
        "{err}"
    );
    for (field, invalid) in [
        ("baseline", json!("../old.json")),
        ("baselineStorage", json!("auto")),
        ("baselineStorage", Value::Null),
        ("version", json!(1)),
        ("version", json!("2")),
        ("outputDirectory", json!("/tmp")),
        ("outputDirectory", json!("schema/sqlite")),
        ("unknown", json!(false)),
    ] {
        let mut config = settings();
        config["python"]["sql"]["migrationDiff"][field] = invalid;
        let err = run(&old, &current, &config).unwrap_err();
        assert!(
            err.contains("settings: smithplates.python.sql.migrationDiff"),
            "{err}"
        );
    }
}
