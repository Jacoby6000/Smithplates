use super::*;
use crate::Strategy;
use serde_json::json;
use std::path::Path;

const SQLITE: &str = "sqlite/tests/service_derived_sql_integration_tests.ssp";
const POSTGRES: &str = "postgres/tests/service_derived_sql_integration_tests_postgres.ssp";
const STUB: &str = "postgres/stubs/testcontainers/postgres.pyi";

fn view<'a>(
    model: &'a Value,
    settings: &'a Value,
    template: &'a str,
    operations: &'a [String],
    strategy: &'a Strategy,
) -> View<'a> {
    View {
        model,
        language: "python",
        settings,
        output: &Value::Null,
        service: "sample.db#RecordStore",
        operations,
        models: &[],
        subject: None,
        tag: None,
        role: "sql",
        variant: template.split_once('/').unwrap().0,
        template,
        id: "",
        package: "custom.storage",
        strategy,
        root: Path::new("."),
    }
}

fn generate(model: &Value, settings: &Value, template: &str) -> String {
    let operations = model["shapes"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, s)| s["type"] == "operation")
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    let strategy = Strategy::new("python").unwrap();
    let view = view(model, settings, template, &operations, &strategy);
    let mut cache = Cache::new(model);
    if matches!(template, SQLITE | POSTGRES) {
        assert!(
            !should_skip(&view, &cache),
            "integration eligibility belongs to build"
        );
    }
    render(&view, &mut cache, &mut Programs::default()).unwrap()
}

fn schema() -> Value {
    json!({"shapes": {
        "smithy.api#String":{"type":"string"},
        "smithy.api#Timestamp":{"type":"timestamp"},
        "sample.db#Record": {
            "type":"structure",
            "traits":{(TABLE):{"name":"records"}},
            "members":{
                "id":{"target":"smithy.api#String","traits":{
                    "smithplates.codegen.sql#sqlPrimaryKey":{},
                    "smithplates.codegen.sql#sqlAutoUuid":{}
                }}
            }
        },
        "sample.db#SaveRecord":{
            "type":"operation",
            "traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"sample.db#Record"}},
            "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"smithy.api#String"}
        },
        "sample.db#ReadRecord":{
            "type":"operation",
            "traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"sample.db#Record"}},
            "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"sample.db#Record"}
        }
    }})
}

#[test]
fn shared_samples_follow_the_selected_operations_and_keep_dialect_setup_separate() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Record"]["members"]["id"]["traits"] = json!({
        "smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlUuid":{}
    });
    shapes["sample.db#Uuid"] = shapes["sample.db#SaveRecord"].clone();
    shapes["sample.db#RecordStore"] = json!({"type":"service","operations":[
        {"target":"sample.db#Uuid"},{"target":"sample.db#SaveRecord"},{"target":"sample.db#ReadRecord"}
    ]});
    let ops = [
        "sample.db#SaveRecord",
        "sample.db#ReadRecord",
        "sample.db#Uuid",
    ]
    .map(String::from);
    let settings = json!({"sql":{
        "sqlite":{"enable":true,"migrationLocation":"sqlite/history"},
        "postgres":{"enable":true,"migrationLocation":"postgres/history"}
    }});
    let strategy = Strategy::new("python").unwrap();
    let mut cache = Cache::new(&model);
    let mut programs = Programs::default();
    for template in [SQLITE, POSTGRES] {
        let v = view(&model, &settings, template, &ops, &strategy);
        let page = render(&v, &mut cache, &mut programs).unwrap();
        let single = json!({"sql":{(v.variant):settings["sql"][v.variant]}});
        assert_eq!(page, generate(&model, &single, template));
        assert!(page.contains(".uuid(id=uuid_.UUID("));
        assert_eq!(page.contains("DELETE FROM records"), template == POSTGRES);
    }
    assert_eq!(cache.services.len(), 1);
    let stub = view(&model, &settings, STUB, &ops, &strategy);
    assert!(!should_skip(&stub, &cache));
    let insert_only = view(&model, &settings, POSTGRES, &ops[..1], &strategy);
    assert!(should_skip(
        &View {
            template: STUB,
            ..insert_only
        },
        &cache
    ));
    assert!(
        render(&insert_only, &mut cache, &mut programs)
            .unwrap()
            .is_empty()
    );
    assert!(!should_skip(&stub, &cache));
    let narrowed = View {
        operations: &ops[..2],
        ..insert_only
    };
    let page = render(&narrowed, &mut cache, &mut programs).unwrap();
    assert!(page.contains(".save_record(id=uuid.UUID("));
}

#[test]
fn checking_the_stub_does_not_evaluate_samples_or_suppress_their_errors() {
    let mut model = schema();
    model["shapes"]["sample.db#Record"]["members"]["loop"] =
        json!({"target":"sample.db#Record","traits":{"smithy.api#required":{}}});
    let ops = ["sample.db#SaveRecord", "sample.db#ReadRecord"].map(String::from);
    let settings = json!({"sql":{"sqlite":{"enable":true},"postgres":{"enable":true}}});
    let strategy = Strategy::new("python").unwrap();
    let mut cache = Cache::new(&model);
    let stub = view(&model, &settings, STUB, &ops, &strategy);
    assert!(!should_skip(&stub, &cache));
    for template in [SQLITE, POSTGRES] {
        let v = view(&model, &settings, template, &ops, &strategy);
        assert_eq!(
            render(&v, &mut cache, &mut Programs::default()).unwrap_err(),
            "recursive SQL integration test sample: sample.db#Record"
        );
    }
    assert!(cache.services.is_empty());
}

#[test]
fn services_with_the_same_operations_keep_their_declared_order_and_output_package() {
    let mut model = schema();
    model["smithy"] = "2.0".into();
    let shapes = &mut model["shapes"];
    shapes["smithplates.codegen.sql#DerivedStruct"] = json!({"type":"structure"});
    shapes["sample.db#AddRecord"] = shapes["sample.db#SaveRecord"].clone();
    for (service, first, next) in [
        (
            "sample.db#Store",
            "sample.db#SaveRecord",
            "sample.db#AddRecord",
        ),
        (
            "sample.db#Other",
            "sample.db#AddRecord",
            "sample.db#SaveRecord",
        ),
    ] {
        shapes[service] = json!({"type":"service","version":"1",
            "traits":{"smithplates.codegen.sql#sqlService":{}},
            "operations":[{"target":first},{"target":next},{"target":"sample.db#ReadRecord"}]
        });
    }
    let settings = json!({"python":{"sql":{
        "sqlite":{"enable":true,"migrationLocation":"db/sqlite"},
        "postgres":{"enable":true,"migrationLocation":"db/postgres"},
        "outputs":[
            {"sourceOutputDir":"src","testOutputDir":"test","packageName":"both"},
            {"sourceOutputDir":"copy","testOutputDir":"selected","packageName":"custom","services":["Store"]}
        ]
    }}});
    let output = crate::generate(&model, &settings, Path::new(".")).unwrap();
    for dialect in ["sqlite", "postgres"] {
        for (dir, package, service, method) in [
            ("test", "both", "store", "save_record"),
            ("test", "both", "other", "add_record"),
            ("selected", "custom", "store", "save_record"),
        ] {
            let path = format!("{dir}/sample/db/{dialect}/test_{service}_derived_sql.py");
            let page = std::str::from_utf8(&output.artifacts[Path::new(&path)]).unwrap();
            assert!(page.contains(&format!("from {package}.{dialect}.{service}_")));
            assert!(page.contains(&format!("{service}_service.{method}(")));
        }
    }
}

#[test]
fn skip_missing_context() {
    let mut model = schema();
    let migration = "sqlite/migrations_service.ssp";
    let settings = json!({"sql":{"sqlite":{"migrationLocation":"db/schema"}}});
    assert!(generate(&model, &Value::Null, migration).is_empty());
    assert!(generate(&model, &settings, migration).contains("datetime('now')"));
    model["shapes"]
        .as_object_mut()
        .unwrap()
        .remove("sample.db#SaveRecord");
    assert!(generate(&model, &settings, SQLITE).is_empty());
    assert!(generate(&model, &settings, STUB).is_empty());
    model["shapes"]
        .as_object_mut()
        .unwrap()
        .remove("sample.db#Record");
    assert!(generate(&model, &settings, migration).is_empty());
}

#[test]
fn prefers_complete_lifecycle_and_uses_declared_input_fields() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Log"] = shapes["sample.db#Record"].clone();
    shapes["sample.db#Log"]["traits"][TABLE]["name"] = "logs".into();
    shapes["sample.db#Append"] = shapes["sample.db#SaveRecord"].clone();
    shapes["sample.db#Append"]["traits"]["smithplates.codegen.sql#sqlDeriveInsert"]["targetTable"] =
        "sample.db#Log".into();
    shapes["sample.db#Append"]["input"]["target"] = "sample.db#LogInput".into();
    shapes["sample.db#LogInput"] = json!({"type":"structure","members":{
        "message":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}},
        "note":{"target":"smithy.api#String"}
    }});
    shapes["sample.db#FindLog"] = shapes["sample.db#ReadRecord"].clone();
    shapes["sample.db#FindLog"]["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["targetTable"] =
        "sample.db#Log".into();
    shapes["sample.db#FindLog"]["output"]["target"] = "sample.db#Log".into();
    shapes["sample.db#RemoveLog"] = json!({"type":"operation",
        "traits":{"smithplates.codegen.sql#sqlDeriveDelete":{"targetTable":"sample.db#Log"}},
        "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
        "output":{"target":"smithy.api#Boolean"}});
    let text = generate(&model, &Value::Null, SQLITE);
    assert!(text.contains("append(message=\"integration-message\", note=None)"));
    assert!(text.contains("find_log(id=entity_id)"));
    assert!(text.contains("remove_log(id=entity_id)"));
    assert!(!text.contains("save_record"));
}

#[test]
fn telemetry_inherits_each_signal_and_uses_root_namespace() {
    let model = schema();
    let mut settings = json!({
        "openTelemetry":{"enabled":true,"metrics":false},
        "sql":{"rootNamespace":"app.internal","openTelemetry":{"metrics":true,"traces":false}}
    });
    for template in [
        "sqlite/sqlite_transaction_run.ssp",
        "postgres/psycopg_transaction_run.ssp",
    ] {
        let text = generate(&model, &settings, template);
        assert!(text.contains("from app.internal.smithplates.codegen import _otel_db"));
        assert!(text.contains("traces=False, metrics=True"));
        assert!(text.contains("grouped=True"));
        assert!(!text.contains("RecordStore"));
    }
    settings["sql"]["openTelemetry"]["metrics"] = false.into();
    assert!(
        !generate(&model, &settings, "postgres/psycopg_transaction_run.ssp").contains("_otel_db")
    );
}

#[test]
fn unit_first_union_samples_use_none_in_both_dialects() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["smithy.api#Unit"] = json!({"type":"structure"});
    shapes["sample.db#Action"] = json!({"type":"union","members":{
        "cancel":{"target":"smithy.api#Unit"}, "copy":{"target":"smithy.api#String"}
    }});
    shapes["sample.db#Record"]["members"]["action"] = json!({"target":"sample.db#Action",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    for dialect in [SQLITE, POSTGRES] {
        let text = generate(&model, &Value::Null, dialect);
        assert!(text.contains("save_record(action=ActionCancel(cancel=None)"));
        assert!(text.contains("fetched.action == ActionCancel(cancel=None)"));
        assert!(!text.contains("Unit"));
    }
}

#[test]
fn nested_samples_and_wrapped_outputs() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Status"] = json!({"type":"enum","members":{"WAITING":{},"DONE":{}}});
    shapes["sample.db#Info"] = json!({"type":"structure","members":{
        "time":{"target":"smithy.api#Timestamp"},
        "status":{"target":"sample.db#Status","traits":{"smithy.api#required":{}}}
    }});
    shapes["sample.db#CreateResult"] =
        json!({"type":"structure","members":{"id":{"target":"smithy.api#String"}}});
    shapes["sample.db#SaveRecord"]["output"]["target"] = "sample.db#CreateResult".into();
    shapes["sample.db#Record"]["members"]["info"] = json!({"target":"sample.db#Info",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    shapes["sample.db#ModifyRecord"] = json!({"type":"operation",
        "traits":{"smithplates.codegen.sql#sqlDeriveUpdate":{"targetTable":"sample.db#Record"}},
        "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
        "output":{"target":"sample.db#Updated"}});
    shapes["sample.db#Updated"] =
        json!({"type":"structure","members":{"changed":{"target":"smithy.api#Boolean"}}});
    let text = generate(
        &model,
        &json!({"sql":{"postgres":{"migrationLocation":"migrations/history/"}}}),
        POSTGRES,
    );
    assert!(text.contains("parents[4] / \"migrations\" / \"history\""));
    assert!(text.contains("from custom.storage.status import Status"));
    assert!(text.contains("entity_id = entity_id_result.id"));
    assert!(text.contains("save_record(info=Info(time=None, status=Status.DONE), transaction=tx)"));
    assert!(text.contains("assert updated.changed is True"));
    assert!(text.contains(
        "assert fetched_after_update.info.time == datetime(2024, 1, 2, tzinfo=timezone.utc)"
    ));
    assert!(text.contains("assert fetched_after_commit.info.status == Status.DONE"));
}

#[test]
fn seeds_foreign_keys_in_dependency_order_and_omits_optional_references() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    let mut team = shapes["sample.db#Record"].clone();
    team["traits"][TABLE]["name"] = "teams".into();
    team["members"]["id"]["traits"]["smithplates.codegen.sql#sqlColumn"] = json!({"name":"pk"});
    team["members"]["group_id"] = json!({"target":"smithy.api#String","traits":{
        "smithy.api#required":{}, "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Group"}
    }});
    shapes["sample.db#Group"] = shapes["sample.db#Record"].clone();
    shapes["sample.db#Group"]["traits"][TABLE]["name"] = "groups".into();
    shapes["sample.db#Team"] = team;
    let members = &mut shapes["sample.db#Record"]["members"];
    members["team_id"] = json!({"target":"smithy.api#String","traits":{
        "smithy.api#required":{}, "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Team","column":"pk"}
    }});
    members["parent_id"] = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Record"}
    }});
    let text = generate(&model, &Value::Null, SQLITE);
    assert_eq!(text.matches("INSERT INTO").count(), 4);
    assert!(text.find("INSERT INTO groups").unwrap() < text.find("INSERT INTO teams").unwrap());
    assert!(text.contains(
        "INSERT INTO teams (pk, group_id) VALUES ('059b6195-4068-3d6f-a1b8-977e0dd90fd1'"
    ));
    assert!(
        text.contains(
            "team_id=uuid.UUID(\"059b6195-4068-3d6f-a1b8-977e0dd90fd1\"), parent_id=None"
        )
    );
    assert!(text.contains("0d75cd92-65a8-356a-b5fb-64c29bb4b931"));
    assert_eq!(
        uuid::sample(&"a".repeat(80)),
        "3c069d82-2c45-34a2-a7c1-6465d6cd0335"
    );
}

#[test]
fn samples_and_seeds_share_renamed_uuid_references_through_updates() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Root"] = shapes["sample.db#Record"].clone();
    shapes["sample.db#Root"]["traits"][TABLE]["name"] = "roots".into();
    shapes["sample.db#Middle"] = json!({"type":"structure","traits":{(TABLE):{"name":"middles"}},
    "members":{"id":{"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlPrimaryKey":{},
        "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Root"}
    }}}});
    shapes["sample.db#Record"]["members"]["parent"] = json!({"target":"smithy.api#String","traits":{
        "smithy.api#required":{}, "smithplates.codegen.sql#sqlColumn":{"name":"parent_fk"},
        "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Middle"}
    }});
    shapes["sample.db#Update"] = json!({"type":"operation",
        "traits":{"smithplates.codegen.sql#sqlDeriveUpdate":{"targetTable":"sample.db#Record"}},
        "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"smithy.api#Boolean"}});
    for template in [SQLITE, POSTGRES] {
        let text = generate(&model, &Value::Null, template);
        for (method, value) in [
            ("save_record", "f5385556-205b-3c6f-9923-991ad8ff031a"),
            ("update", "6aa3a15f-efec-33d3-9c0f-f20c17932596"),
        ] {
            for table in ["roots", "middles"] {
                assert!(text.contains(&format!("INSERT INTO {table} (id) VALUES ('{value}')")));
            }
            assert!(text.contains(&format!("{method}(parent=uuid.UUID(\"{value}\")")));
        }
    }
}

#[test]
fn distinct_uuid_references_seed_both_rows_and_require_returned_key() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Parent"] = shapes["sample.db#Record"].clone();
    shapes["sample.db#Parent"]["traits"][TABLE]["name"] = "parents".into();
    shapes["sample.db#Parent"]["members"]["code"] = json!({"target":"smithy.api#String",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlUniqueIndex":{}}});
    shapes["smithy.api#Integer"] = json!({"type":"integer"});
    shapes["sample.db#Parent"]["members"]["number"] = json!({"target":"smithy.api#Integer",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlUniqueIndex":{}}});
    for key in ["source", "destination"] {
        shapes["sample.db#Record"]["members"][key] = json!({"target":"smithy.api#String","traits":{
            "smithy.api#required":{}, "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Parent"}
        }});
    }
    for template in [SQLITE, POSTGRES] {
        let text = generate(&model, &Value::Null, template);
        for (key, suffix, number) in [("source", "", 42), ("destination", "-1", 44)] {
            let id = uuid::sample(key);
            for updated in [false, true] {
                let id = uuid::sample(&samples::suffix(key, updated));
                let code = samples::suffix(&format!("code{suffix}"), updated);
                let number = if updated { number + 1 } else { number };
                assert!(text.contains(&format!(
                    "INSERT INTO parents (id, code, number) VALUES ('{id}', 'integration-{code}', {number})"
                )));
            }
            assert!(text.contains(&format!("{key}=uuid.UUID(\"{id}\")")));
        }
    }
    model["shapes"]["sample.db#Saved"] = json!({"type":"structure","members":{
        "source":{"target":"smithy.api#String"}
    }});
    model["shapes"]["sample.db#SaveRecord"]["output"]["target"] = "sample.db#Saved".into();
    for template in [SQLITE, POSTGRES] {
        assert!(generate(&model, &Value::Null, template).is_empty());
    }
}

#[test]
fn skip_composite_lifecycle_and_its_stub() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Record"]["members"]["token"] = json!({"target":"smithy.api#String",
        "traits":{"smithplates.codegen.sql#sqlUuid":{}, "smithplates.codegen.sql#sqlPrimaryKey":{}}});
    shapes["sample.db#Created"] = json!({"type":"structure","members":{
        "id":{"target":"smithy.api#String"}, "token":{"target":"smithy.api#String"}
    }});
    shapes["sample.db#SaveRecord"]["output"]["target"] = "sample.db#Created".into();
    for template in [SQLITE, POSTGRES, STUB] {
        assert!(generate(&model, &Value::Null, template).is_empty());
    }
}

#[test]
fn postgres_resets_only_the_caller_supplied_uuid_key_and_keeps_its_parent() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample.db#Parent"] = shapes["sample.db#Record"].clone();
    shapes["sample.db#Parent"]["traits"][TABLE]["name"] = "parents".into();
    shapes["sample.db#Record"]["members"]["id"]["traits"] = json!({
        "smithplates.codegen.sql#sqlPrimaryKey":{},
        "smithplates.codegen.sql#sqlColumn":{"name":"pk"},
        "smithplates.codegen.sql#sqlForeignKey":{"references":"sample.db#Parent"}
    });
    let pg = generate(&model, &Value::Null, POSTGRES);
    let key = uuid::sample("pk");
    assert!(pg.contains(&format!("DELETE FROM records WHERE pk = '{key}';")));
    assert_eq!(pg.matches("DELETE FROM").count(), 1);
    assert!(pg.contains(&format!("INSERT INTO parents (id) VALUES ('{key}')")));
    assert_eq!(
        pg.matches(&format!("save_record(id=uuid.UUID(\"{key}\")"))
            .count(),
        3
    );
    assert!(pg.contains(&format!(
        "assert fetched_after_commit.id == uuid.UUID(\"{key}\")"
    )));
    assert!(!generate(&model, &Value::Null, SQLITE).contains("DELETE FROM"));
    assert!(!generate(&schema(), &Value::Null, POSTGRES).contains("DELETE FROM"));
}

#[test]
fn generated_only_insert_has_no_leading_comma_in_transactions() {
    let model = schema();
    assert!(
        generate(&model, &Value::Null, SQLITE).contains(".save_record(transaction=connection)")
    );
    assert!(generate(&model, &Value::Null, POSTGRES).contains(".save_record(transaction=tx)"));
}

#[test]
fn postgres_isolates_unique_uuid_samples_with_a_generated_key() {
    for foreign in [false, true] {
        let mut model = schema();
        let shapes = &mut model["shapes"];
        let mut traits = json!({"smithy.api#required":{}, "smithplates.codegen.sql#sqlUniqueIndex":{},
            "smithplates.codegen.sql#sqlColumn":{"name":"token_uid"}});
        if foreign {
            shapes["sample.db#Parent"] = shapes["sample.db#Record"].clone();
            shapes["sample.db#Parent"]["traits"][TABLE]["name"] = "parents".into();
            traits["smithplates.codegen.sql#sqlForeignKey"] =
                json!({"references":"sample.db#Parent"});
        } else {
            traits["smithplates.codegen.sql#sqlUuid"] = json!({});
        }
        shapes["sample.db#Record"]["members"]["token"] =
            json!({"target":"smithy.api#String","traits":traits});
        let pg = generate(&model, &Value::Null, POSTGRES);
        let value = uuid::sample("token_uid");
        assert!(pg.contains(&format!("DELETE FROM records WHERE token_uid = '{value}';")));
        assert_eq!(pg.matches("DELETE FROM").count(), 1);
        assert_eq!(
            pg.matches(&format!("save_record(token=uuid.UUID(\"{value}\")"))
                .count(),
            3
        );
        assert!(pg.contains(&format!(
            "assert fetched_after_commit.token == uuid.UUID(\"{value}\")"
        )));
        if foreign {
            assert!(pg.contains(&format!("INSERT INTO parents (id) VALUES ('{value}')")));
        }
        assert!(!generate(&model, &Value::Null, SQLITE).contains("DELETE FROM"));
    }
}
