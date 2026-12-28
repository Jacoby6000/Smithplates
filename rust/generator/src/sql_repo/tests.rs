use super::*;
use crate::Strategy;
use serde_json::{Value, json};
use std::path::Path;

fn generate(model: &Value, settings: &Value, postgres: bool) -> Result<String, String> {
    if postgres {
        generate_template(model, settings, "postgres", "postgres/service_psycopg.ssp")
    } else {
        generate_template(model, settings, "sqlite", "sqlite/service_aiosqlite.ssp")
    }
}

fn generate_template(
    model: &Value,
    settings: &Value,
    variant: &str,
    template: &str,
) -> Result<String, String> {
    let operations = model["shapes"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, shape)| shape["type"] == "operation")
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    let view = View {
        model,
        settings,
        operations: &operations,
        models: &[],
        output: &Value::Null,
        service: "sample#Events",
        language: "python",
        role: "sql",
        subject: None,
        tag: None,
        variant,
        template,
        id: "",
        package: "custom.store",
        strategy: &Strategy::new("python")?,
        root: Path::new("."),
    };
    let sql = crate::sql_ir::extract(model, &[])?;
    let mut programs = Programs::default();
    if template == "models/models.ssp" {
        crate::sql_models::Cache::new(model).render(&view, &mut programs, &sql)
    } else {
        render(&view, &mut programs, &sql)
    }
}

fn schema() -> Value {
    json!({"shapes": {
        "smithy.api#Integer": {"type":"integer"},
        "smithy.api#Timestamp": {"type":"timestamp"},
        "smithy.api#Document": {"type":"document"},
        "sample#Time": {"type":"timestamp","traits":{"smithy.api#timestampFormat":"epoch-seconds"}},
        "sample#Event": {
            "type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"events"}},
            "members": {
                "changed":{"target":"sample#Time","traits":{"smithplates.codegen.sql#sqlUpdatedTimestamp":{}}},
                "tenant":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
                "sequence":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlColumn":{"name":"seq"}}},
                "recorded":{"target":"sample#Time","traits":{"smithplates.codegen.sql#sqlColumnIndex":{"index":5}}},
                "published":{"target":"sample#Time","traits":{"smithy.api#timestampFormat":"date-time"}},
                "data":{"target":"smithy.api#Document","traits":{"smithy.api#required":{}}}
            }
        },
        "sample#Changed":{"type":"structure","members":{"ok":{"target":"smithy.api#Boolean"}}},
        "sample#Save":{
            "type":"operation","traits":{"smithplates.codegen.sql#sqlDeriveUpdate":{"targetTable":"sample#Event"}},
            "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"sample#Changed"}
        },
        "sample#Find":{
            "type":"operation","traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"sample#Event"}},
            "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"sample#Event"}
        }
    }})
}

#[test]
fn json_insert_wrapper_requires_matching_uuid_fields() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["smithy.api#String"] = json!({"type":"string"});
    shapes["sample#Event"]["members"]["id"] = json!({"target":"smithy.api#String",
        "traits":{"smithplates.codegen.sql#sqlAutoUuid":{}}});
    shapes["sample#Event"]["members"]["data"] = json!({"target":"sample#Created",
        "traits":{"smithplates.codegen.sql#sqlJson":{}}});
    shapes["sample#Created"] = json!({"type":"structure","members":{
        "id":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}
    }});
    shapes["sample#Create"] = json!({"type":"operation",
        "traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"sample#Event"}},
        "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"sample#Created"}});
    for pg in [false, true] {
        let error = generate(&model, &Value::Null, pg).unwrap_err();
        assert!(
            error.contains("sample#Created$id: conflicting UUID mapping"),
            "{error}"
        );
    }
    model["shapes"]["sample#Created"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlUuid"] =
        json!({});
    for pg in [false, true] {
        let text = generate(&model, &Value::Null, pg).unwrap();
        assert!(text.contains("str(_require_uuid(value.id))"));
        assert!(text.contains("uuid.UUID(cast(str, data[\"id\"]))"));
    }
}

#[test]
fn union_validators_and_repositories_decode_nested_sparse_uuid_members() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["smithy.api#String"] = json!({"type":"string"});
    shapes["smithy.api#Boolean"] = json!({"type":"boolean"});
    shapes["sample#Event"]["members"]["data"] = json!({"target":"sample#uuid",
        "traits":{"smithplates.codegen.sql#sqlJson":{}}});
    shapes["sample#uuid"] = json!({"type":"union","members":{"ids":{"target":"sample#Groups"}}});
    shapes["sample#Groups"] = json!({"type":"map","traits":{"smithy.api#sparse":{}},
        "key":{"target":"smithy.api#String"},"value":{"target":"sample#Ids"}});
    shapes["sample#Ids"] = json!({"type":"list","member":{"target":"smithy.api#String",
        "traits":{"smithy.api#sparse":{},"smithplates.codegen.sql#sqlUuid":{}}}});

    let check_decode = |page: &str| {
        assert!(page.contains("import uuid as uuid_"));
        assert!(page.contains("uuid_.UUID(cast(str, item)) if item is not None else None"));
        assert!(page.contains("if mapped_value is not None else None"));
    };
    let models = generate_template(&model, &Value::Null, "shared", "models/models.ssp").unwrap();
    check_decode(&models);
    assert!(models.contains("ids: dict[str, list[uuid_.UUID | None] | None]"));
    assert!(models.contains("def validate_uuid("));
    for forbidden in ["psycopg", "sqlite", "_require_uuid", "_dump_"] {
        assert!(!models.contains(forbidden));
    }
    for postgres in [false, true] {
        let repo = generate(&model, &Value::Null, postgres).unwrap();
        check_decode(&repo);
        assert!(repo.contains("str(_require_uuid(item)) if item is not None else None"));
    }
}

#[test]
fn epoch_json_dump_uses_local_timezone_with_an_enum_of_the_same_name() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    shapes["sample#Event"]["members"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| key == "tenant");
    shapes["sample#Event"]["members"]["action"] = json!({
        "target":"sample#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}
    });
    shapes["sample#Action"] =
        json!({"type":"union","members":{"delay":{"target":"sample#json_epoch_seconds"}}});
    shapes["sample#json_epoch_seconds"] = json!({"type":"structure","members":{
        "region":{"target":"sample#timezone"},
        "until":{"target":"sample#Time","traits":{"smithy.api#required":{}}}
    }});
    shapes["sample#timezone"] = json!({"type":"enum","members":{"EAST":{}}});
    shapes["sample#Schedule"] =
        json!({"type":"operation","input":{"target":"sample#json_epoch_seconds"}});
    for postgres in [false, true] {
        let repo = generate(&model, &Value::Null, postgres).unwrap();
        assert!(repo.contains("from custom.store.timezone import timezone"));
        assert!(repo.contains("def _json_dump_epoch_seconds(value: float | datetime) -> str:\n    from datetime import datetime, timezone"));
        assert!(repo.contains("def _dump_json_epoch_seconds(value: json_epoch_seconds)"));
        assert!(repo.contains("_json_dump_epoch_seconds(value.until)"));
        assert!(!repo.contains("\nfrom datetime import datetime, timezone"));
    }
}

#[test]
fn canonical_operation_ids_follow_service_declaration_order() {
    let mut model = schema();
    let shapes = &mut model["shapes"];
    // The projection lists operations by ID, but the service declares Save first.
    shapes.as_object_mut().unwrap().sort_keys();
    shapes["sample#Events"] = json!({"type":"service","operations":[
        {"target":"sample#Save"},{"target":"sample#Find"}
    ]});
    let repo = generate(&model, &Value::Null, false).unwrap();
    assert!(repo.find("async def save(").unwrap() < repo.find("async def find(").unwrap());
}

#[test]
fn composite_keys_physical_names_and_timestamp_formats() {
    let model = schema();
    let sqlite = generate(&model, &Value::Null, false).unwrap();
    assert!(sqlite.contains("SET published = ?, data = ?, recorded = ?, changed = unixepoch('subsec')\nWHERE tenant = ? AND seq = ? RETURNING changed;"));
    assert!(sqlite.contains("None if published is None else _timestamp_bind_datetime(published)"));
    assert!(
        sqlite.contains("None if recorded is None else _timestamp_bind_epoch_seconds(recorded)")
    );
    assert!(sqlite.contains("sequence=_read_int_col(named_row, \"seq\")"));
    assert!(sqlite.contains("def _read_str_col("));
    assert!(sqlite.contains("ok=row is not None,"));
    let pg = generate(&model, &Value::Null, true).unwrap();
    assert!(pg.contains("changed = ROUND(EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::numeric, 3)\nWHERE tenant = %s AND seq = %s RETURNING changed;"));
    assert!(pg.contains("from decimal import Decimal"));
    assert!(pg.contains("def _timestamp_bind_epoch_seconds(value: datetime) -> Decimal:"));
    assert!(!pg.contains("_timestamp_bind_datetime"));
}

#[test]
fn telemetry_inherits_and_overrides_per_signal() {
    let model = schema();
    let mut config = json!({"openTelemetry":{"enabled":true,"traces":false},"sql":{"rootNamespace":"internal.db"}});
    let pg = generate(&model, &config, true).unwrap();
    assert!(pg.contains("from internal.db.smithplates.codegen import _otel_db"));
    assert!(pg.contains("from custom.store.postgres.psycopg_transaction_run import run"));
    assert!(pg.contains("\"postgresql\", \"Events\", \"Save\""));
    assert!(pg.contains("traces=False, metrics=True"));
    assert_eq!(pg.matches("otel_operation.returned =").count(), 2);
    assert_eq!(pg.matches("otel_operation.affected =").count(), 1);
    config["sql"]["openTelemetry"] = json!({"metrics":false});
    assert!(!generate(&model, &config, false).unwrap().contains("otel"));
    config["sql"]["openTelemetry"]["traces"] = json!(true);
    let sqlite = generate(&model, &config, false).unwrap();
    assert!(sqlite.contains("traces=True, metrics=False"));
    assert!(!sqlite.contains("otel_operation."));
}

#[test]
fn ambiguous_join_is_rejected_before_rendering() {
    let mut model = schema();
    model["shapes"]["sample#Item"] = json!({
        "type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},
        "members":{
            "key":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
            "a":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"sample#Event","column":"seq"}}},
            "b":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"sample#Event","column":"seq"}}}
        }
    });
    let find = &mut model["shapes"]["sample#Find"];
    find["output"]["target"] = json!("smithplates.codegen.sql#DerivedStruct");
    find["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["joins"] =
        json!([{"table":"sample#Item"}]);
    assert!(
        generate(&model, &Value::Null, false)
            .unwrap_err()
            .contains("multiple @sqlForeignKey")
    );
}
