use super::*;
use crate::Strategy;
use serde_json::{Value, json};
use std::path::Path;

fn generate(model: &Value, settings: &Value, postgres: bool) -> Result<String, String> {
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
        variant: if postgres { "postgres" } else { "sqlite" },
        template: if postgres {
            "postgres/service_psycopg.ssp"
        } else {
            "sqlite/service_aiosqlite.ssp"
        },
        id: "",
        package: "custom.store",
        strategy: &Strategy::new("python")?,
        root: Path::new("."),
    };
    render(&view, &mut Programs::default())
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
            .contains("ambiguous foreign key")
    );
}
