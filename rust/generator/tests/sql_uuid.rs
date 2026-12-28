use serde_json::{Value, json};
use smithplates::{Generation, generate};
use std::path::Path;

fn config() -> Value {
    json!({"python":{"sql":{
        "sqlite":{"enable":true,"migrationLocation":"db/migrations/sqlite"},
        "postgres":{"enable":true,"migrationLocation":"db/migrations/postgres"},
        "outputs":[{"sourceOutputDir":"src/generated","testOutputDir":"test"}]
    }}})
}

fn model() -> Value {
    let key = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlAutoUuid":{}
    }});
    json!({"smithy":"2.0","shapes":{
        "smithplates.codegen.sql#DerivedStruct":{"type":"structure","members":{}},
        "example#Store":{"type":"service","version":"1","traits":{"smithplates.codegen.sql#sqlService":{}},
            "operations":[{"target":"example#Create"},{"target":"example#Get"}]},
        "example#Create":{"type":"operation","input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"example#Created"},
            "traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"example#Entry"}}},
        "example#Get":{"type":"operation","input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"example#Entry"},
            "traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"example#Entry"}}},
        "example#Created":{"type":"structure","members":{
            "id":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}
        }},
        "example#Entry":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"entries"}},
            "members":{"id":key,"str":{"target":"smithy.api#String"},
                "parent_id":{"target":"smithy.api#String","traits":{
                    "smithplates.codegen.sql#sqlForeignKey":{"references":"example#Parent"}
                }}}},
        "example#Parent":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"parents"}},
            "members":{"id":key,"owner_id":{"target":"smithy.api#String","traits":{
                "smithy.api#required":{},"smithplates.codegen.sql#sqlForeignKey":{"references":"example#Owner"}
            }}}},
        "example#Owner":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"owners"}},
            "members":{"label":{"target":"smithy.api#String"},"id":key}}
    }})
}

fn text<'a>(output: &'a Generation, path: &str) -> &'a str {
    std::str::from_utf8(&output.artifacts[Path::new(path)]).unwrap()
}

#[test]
fn nullable_parent_guards_a_required_join_by_its_key_in_both_drivers_and_protocols() {
    let mut input = model();
    let get = &mut input["shapes"]["example#Get"];
    get["output"]["target"] = "smithplates.codegen.sql#DerivedStruct".into();
    get["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["joins"] = json!([
        {"table":"example#Parent","type":"left","tableAlias":"p"},
        {"table":"example#Owner","type":"left","tableAlias":"o"}
    ]);
    let mut settings = config();
    for external in [false, true] {
        if external {
            settings["python"]["enableExternalTemplates"] = true.into();
            settings["python"]["sql"]["additionalTemplatesDirectory"] =
                "templates/external/sql-additional-templates-override".into();
        }
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        assert_eq!(protocol.contains("custom protocol override"), external);
        assert!(protocol.contains("parent: Parent | None"));
        assert!(protocol.contains("owner: Owner | None"));
        for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
            let repo = text(&output, &format!("src/generated/example/{path}"));
            assert!(repo.contains("LEFT JOIN owners AS o ON p.owner_id = o.id"));
            assert!(repo.contains("if row[6] is None"));
            assert!(repo.contains("id=_read_uuid(row, 6)"));
        }
    }
}

#[test]
fn uuid_bind_and_lifecycle_survive_str_and_uuid_names() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#uuid"] = json!({"type":"structure","members":{
        "key":{"target":"smithy.api#String","traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlUuid":{}}}
    }});
    shapes["example#Entry"]["members"]["info"] = json!({"target":"example#uuid",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    let sqlite = text(&output, "src/generated/example/sqlite/store_aiosqlite.py");
    assert!(sqlite.contains("None if parent_id is None else _bind_uuid(parent_id)"));
    assert!(
        sqlite.contains(
            "def _bind_uuid(value: object) -> str:\n    return str(_require_uuid(value))"
        )
    );
    let pg = text(&output, "src/generated/example/postgres/store_psycopg.py");
    assert!(pg.contains("None if parent_id is None else _require_uuid(parent_id)"));
    for (dialect, repo) in [("sqlite", sqlite), ("postgres", pg)] {
        assert_eq!(repo.matches("def _read_uuid_col(").count(), 1);
        assert!(repo.contains("return _map_to_uuid(data)"));
        let tests = text(
            &output,
            &format!("test/example/{dialect}/test_store_derived_sql.py"),
        );
        assert!(tests.contains("import uuid as uuid_"));
        assert!(tests.contains("info=uuid(key=uuid_.UUID("));
        assert!(tests.contains("isinstance(entity_id, uuid_.UUID)"));
        assert!(tests.contains("assert fetched.id == entity_id"));
    }
}

#[test]
fn returning_cannot_retype_a_plain_table_key() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    let created = &mut shapes["example#Created"];
    created["traits"] = json!({"smithplates.codegen.sql#sqlTable":{"name":"created"}});
    created["members"]["id"]["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
    shapes["example#GetCreated"] = shapes["example#Get"].clone();
    shapes["example#GetCreated"]["output"]["target"] = "example#Created".into();
    shapes["example#GetCreated"]["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["targetTable"] =
        "example#Created".into();
    shapes["example#Store"]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target":"example#GetCreated"}));
    let err = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$id: incompatible UUID mapping"),
        "{err}"
    );
    input["shapes"]["example#Created"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlUuid"] =
        json!({});
    generate(&input, &config(), Path::new(".")).unwrap();
}

#[test]
fn returning_nullable_uuid_requires_an_optional_field() {
    for declared in [false, true] {
        let mut input = model();
        let parent = &mut input["shapes"]["example#Created"]["members"]["parent_id"];
        *parent = json!({"target":"smithy.api#String","traits":{"smithy.api#required":{}}});
        if declared {
            parent["traits"]["smithplates.codegen.sql#sqlUuid"] = json!({});
        }
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message
                .contains("example#Created$parent_id: nullable UUID column"),
            "{err}"
        );
        input["shapes"]["example#Created"]["members"]["parent_id"]["traits"]
            .as_object_mut()
            .unwrap()
            .remove("smithy.api#required");
        let output = generate(&input, &config(), Path::new(".")).unwrap();
        let models = text(&output, "src/generated/example/models/store_models.py");
        assert!(
            models.contains("class Created:\n    id: uuid.UUID\n    parent_id: uuid.UUID | None")
        );
    }
}

#[test]
fn uuid_aliases_cannot_shadow_python_builtins() {
    for alias in ["str", "list", "isinstance", "TypeError"] {
        let mut input = model();
        let id = format!("example#{alias}");
        input["shapes"][&id] =
            json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
        input["shapes"]["example#Entry"]["members"]["id"]["target"] = id.into();
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message
                .contains(&format!("UUID alias {alias} shadows a Python builtin")),
            "{err}"
        );
    }
}

#[test]
fn uuid_binders_avoid_all_method_parameters() {
    let mut input = model();
    let members = &mut input["shapes"]["example#Entry"]["members"];
    for key in [
        "_bind_uuid",
        "_bind_uuid_",
        "_require_uuid",
        "_require_uuid_",
    ] {
        members[key] = json!({"target":"smithy.api#String","traits":{
            "smithy.api#required":{}, "smithplates.codegen.sql#sqlUuid":{}
        }});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for (path, helper) in [
        ("sqlite/store_aiosqlite.py", "_bind_uuid"),
        ("postgres/store_psycopg.py", "_require_uuid"),
    ] {
        let repo = text(&output, &format!("src/generated/example/{path}"));
        assert!(repo.contains(&format!("{helper}__ = {helper}\n")));
        assert!(repo.contains(&format!("{helper}__({helper})")));
        assert!(repo.contains(&format!(
            "None if parent_id is None else {helper}__(parent_id)"
        )));
    }
}

#[test]
fn uuid_alias_named_string_keeps_its_own_json_codec() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#String"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    for (key, list, target) in [
        ("contacts", "Contacts", "example#String"),
        ("labels", "Labels", "smithy.api#String"),
    ] {
        shapes[format!("example#{list}")] = json!({"type":"list","member":{"target":target}});
        shapes["example#Entry"]["members"][key] = json!({"target":format!("example#{list}"),
            "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
        let repo = text(&output, &format!("src/generated/example/{path}"));
        assert_eq!(repo.matches("def _json_bind_collection_").count(), 2);
        assert!(repo.contains("[str(_require_uuid(item)) for item in value]"));
        assert!(repo.contains("[uuid.UUID(cast(str, item)) for item in"));
        assert!(repo.contains("[cast(str, item) for item in"));
    }
}

#[test]
fn returning_checks_uuid_elements_through_sparse_maps_and_lists() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Id"] = json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    for (group, list, target) in [
        ("Stored", "Ids", "example#Id"),
        ("Returned", "Values", "smithy.api#String"),
    ] {
        shapes[format!("example#{list}")] = json!({"type":"list","member":{"target":target}});
        shapes[format!("example#{group}")] = json!({"type":"map","traits":{"smithy.api#sparse":{}},
            "key":{"target":"smithy.api#String"},"value":{"target":format!("example#{list}")}});
    }
    shapes["example#Entry"]["members"]["contacts"] = json!({"target":"example#Stored",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    shapes["example#Created"]["members"]["contacts"] =
        json!({"target":"example#Returned","traits":{"smithy.api#required":{}}});
    let run = |input: &Value| generate(input, &config(), Path::new("."));
    let err = run(&input).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$contacts: incompatible UUID mapping"),
        "{err}"
    );
    input["shapes"]["example#Values"]["member"]["target"] = "example#Id".into();
    run(&input).unwrap();
    input["shapes"]["example#Returned"]["traits"] = json!({});
    assert!(
        run(&input)
            .unwrap_err()
            .message
            .contains("incompatible UUID mapping")
    );
}
