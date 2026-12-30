use super::*;
use crate::Strategy;
use serde_json::{Value, json};
use std::path::Path;

fn view<'a>(model: &'a Value, strategy: &'a Strategy, ops: &'a [String]) -> View<'a> {
    View {
        model,
        language: "python",
        settings: &Value::Null,
        output: &Value::Null,
        service: "demo.db#Class",
        operations: ops,
        models: &[],
        subject: None,
        tag: None,
        role: "sql",
        variant: "shared",
        template: "service_protocol.ssp",
        id: "python.sql.db.service_protocol",
        package: "custom.repo",
        strategy,
        root: Path::new("."),
    }
}

#[test]
fn decoded_union_validators_follow_the_table_without_a_dialect() {
    let strategy = Strategy::new("python").unwrap();
    let mut model = json!({"shapes":{
        "smithy.api#String":{"type":"string"},
        "demo.db#Job":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"jobs"}},
            "members":{"action":{"target":"demo.db#JobAction","traits":{"smithplates.codegen.sql#sqlJson":{}}}}},
        "smithy.api#Unit":{"type":"structure"},
        "demo.db#JobId":{"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
        "demo.db#JobAction":{"type":"union","members":{"copy":{"target":"demo.db#CopyAction"},"cancel":{"target":"smithy.api#Unit"}}},
        "demo.db#CopyAction":{"type":"structure","members":{"source":{"target":"demo.db#JobId","traits":{"smithy.api#required":{}}}}}
    }});
    let render = |model: &Value| {
        let v = View {
            template: "models/models.ssp",
            ..view(model, &strategy, &[])
        };
        Cache::new(model).render(&v, &mut Programs::default(), &Default::default())
    };
    let page = render(&model).unwrap();
    assert!(page.contains("def validate_job_action(data: _Mapping[str, object]) -> JobAction:"));
    assert!(page.contains("def _map_to_CopyAction("));
    assert!(page.contains("copy=_map_to_CopyAction("));
    assert!(page.contains("import uuid\n"));
    assert!(page.contains("JobId = uuid.UUID"));
    assert!(page.contains("source: JobId"));
    assert!(page.contains("source=uuid.UUID(cast(str, data[\"source\"]))"));
    assert!(page.contains("cancel: None"));
    assert!(page.contains("cancel=None,"));
    assert!(!page.contains("_map_to_Unit"));
    assert!(!page.contains("_dump_"));
    let mut shadow = model.clone();
    shadow["shapes"]["demo.db#dataclass"] = model["shapes"]["demo.db#JobId"].clone();
    shadow["shapes"]["demo.db#CopyAction"]["members"]["source"]["target"] =
        json!("demo.db#dataclass");
    assert_eq!(
        render(&shadow).unwrap_err(),
        "SQL UUID alias shadows dataclass decorator"
    );
    shadow["shapes"]["demo.db#Job"]["members"]["action"]["target"] = json!("demo.db#Ids");
    shadow["shapes"]["demo.db#Ids"] = json!({"type":"list","member":{
        "target":"demo.db#dataclass","traits":{"smithplates.codegen.sql#sqlUuid":{}}
    }});
    assert_eq!(
        render(&shadow).unwrap_err(),
        "SQL UUID alias shadows dataclass decorator"
    );
    shadow["shapes"]["demo.db#dataclass"] = json!({"type":"string"});
    assert_eq!(
        render(&shadow).unwrap_err(),
        "SQL UUID alias shadows dataclass decorator"
    );
    shadow["shapes"]["demo.db#Ids"]["member"] = json!({"target":"demo.db#dataclass"});
    let page = render(&shadow).unwrap();
    assert!(!page.contains("dataclass = "));
    assert!(page.contains("action: list[str]"));
    model["shapes"]["demo.db#validate_job_action"] = json!({"type":"structure"});
    model["shapes"]["demo.db#Job_Action"] = model["shapes"]["demo.db#JobAction"].clone();
    for id in ["demo.db#validate_job_action", "demo.db#Job_Action"] {
        model["shapes"]["demo.db#Job"]["members"]["other"] = json!({"target":id});
        assert_eq!(
            render(&model).unwrap_err(),
            "duplicate SQL union validator validate_job_action"
        );
    }
    for symbol in ["cast", "ValueError", "_map_to_CopyAction"] {
        let id = format!("demo.db#{symbol}");
        model["shapes"][&id] = json!({"type":"structure"});
        model["shapes"]["demo.db#Job"]["members"]["other"] = json!({"target":id});
        assert!(render(&model).unwrap_err().contains(symbol));
    }
    model["shapes"]["demo.db#Job"]["members"]
        .as_object_mut()
        .unwrap()
        .remove("other");
    model["shapes"]["demo.db#JobActionCopy"] = model["shapes"]["demo.db#CopyAction"].clone();
    model["shapes"]["demo.db#JobAction"]["members"]["copy"]["target"] =
        json!("demo.db#JobActionCopy");
    assert!(
        render(&model)
            .unwrap_err()
            .contains("duplicate SQL model export JobActionCopy")
    );
}

#[test]
fn sparse_union_uuid_alias_uses_the_same_module_as_its_validator() {
    let strategy = Strategy::new("python").unwrap();
    let model = json!({"shapes":{
        "demo.db#Job":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"jobs"}},
            "members":{"action":{"target":"demo.db#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}}}},
        "demo.db#Action":{"type":"union","members":{"assign":{"target":"demo.db#Ids"}}},
        "demo.db#Ids":{"type":"list","traits":{"smithy.api#sparse":{}},"member":{
            "target":"shared#uuid","traits":{"smithplates.codegen.sql#sqlUuid":{}}
        }},
        "shared#uuid":{"type":"string"}
    }});
    let v = View {
        template: "models/models.ssp",
        ..view(&model, &strategy, &[])
    };
    let page = Cache::new(&model)
        .render(&v, &mut Programs::default(), &Default::default())
        .unwrap();
    assert!(page.contains("import uuid as uuid_\n"));
    assert!(page.contains("uuid = uuid_.UUID"));
    assert!(page.contains("assign: list[uuid | None]"));
    assert!(page.contains("uuid_.UUID(cast(str, item)) if item is not None else None"));
}

#[test]
fn union_validator_locals_allow_lowercase_model_names() {
    let strategy = Strategy::new("python").unwrap();
    let mut model = json!({"shapes":{
        "demo.db#Job":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"jobs"}},
            "members":{"action":{"target":"demo.db#data","traits":{"smithplates.codegen.sql#sqlJson":{}}}}},
        "demo.db#data":{"type":"union","members":{"state":{"target":"demo.db#present"}}},
        "demo.db#present":{"type":"enum","members":{"PENDING":{}}}
    }});
    let render = |model: &Value| {
        let v = View {
            template: "models/models.ssp",
            ..view(model, &strategy, &[])
        };
        Cache::new(model)
            .render(&v, &mut Programs::default(), &Default::default())
            .unwrap()
    };
    let page = render(&model);
    assert!(page.contains("def validate_data(data: _Mapping[str, object]) -> data:"));
    assert!(page.contains("if len(present_) != 1:"));
    assert!(page.contains("state=present(data[\"state\"])"));
    model["shapes"]["demo.db#id"] = model["shapes"]["demo.db#present"].clone();
    model["shapes"]["demo.db#data"]["members"]["state"]["target"] = json!("demo.db#id");
    let page = render(&model);
    assert!(page.contains("from custom.repo.id import id"));
    assert!(page.contains("state: id\n"));
    assert!(page.contains("state=id(data[\"state\"])"));
    model["shapes"]["demo.db#data"]["members"]["state"]["target"] = json!("demo.db#present");
    model["shapes"]["demo.db#bytes"] = model["shapes"]["demo.db#data"].clone();
    model["shapes"]["demo.db#Job"]["members"]["action"]["target"] = json!("demo.db#bytes");
    assert!(render(&model).contains("def validate_bytes("));
    model["shapes"]["demo.db#Job"]["members"]["action"]["target"] = json!("demo.db#Action");
    model["shapes"]["demo.db#Action"] =
        json!({"type":"union","members":{"copy":{"target":"demo.db#data"}}});
    model["shapes"]["demo.db#data"]["type"] = json!("structure");
    let page = render(&model);
    assert!(page.contains("def _map_to_data(data_: _Mapping[str, object]) -> data:"));
    assert!(page.contains("return data("));
    assert!(page.contains("present(data_[\"state\"])"));
}

#[test]
fn union_payloads_keep_sparse_values_and_check_enum_availability() {
    let strategy = Strategy::new("python").unwrap();
    let mut model = json!({"shapes":{
        "demo.db#Job":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"jobs"}},
            "members":{"action":{"target":"demo.db#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}}}},
        "demo.db#Action":{"type":"union","members":{"copy":{"target":"demo.db#item"}}},
        "demo.db#item":{"type":"structure","members":{
            "times":{"target":"demo.db#Times","traits":{"smithy.api#required":{}}},
            "states":{"target":"demo.db#States","traits":{"smithy.api#required":{}}}
        }},
        "demo.db#Times":{"type":"list","traits":{"smithy.api#sparse":{}},"member":{"target":"smithy.api#Timestamp"}},
        "demo.db#States":{"type":"map","traits":{"smithy.api#sparse":{}},"value":{"target":"demo.db#key"}},
        "demo.db#key":{"type":"enum","members":{"PENDING":{}}},
        "shared#Status":{"type":"enum","members":{"NEW":{}}},
        "demo.db#Copy":{"type":"operation","input":{"target":"demo.db#item"}}
    }});
    let ops = ["demo.db#Copy".to_owned()];
    let render = |model: &Value| {
        let v = View {
            template: "models/models.ssp",
            ..view(model, &strategy, &ops)
        };
        Cache::new(model).render(&v, &mut Programs::default(), &Default::default())
    };
    let page = render(&model).unwrap();
    assert!(page.contains("times: list[datetime | None]"));
    assert!(page.contains("_map_json_timestamp(item) if item is not None else None"));
    assert!(page.contains("states: dict[str, key | None]"));
    assert!(page.contains("key(mapped_value) if mapped_value is not None else None"));
    assert!(page.contains("for key_, mapped_value in"));
    model["shapes"]["demo.db#States"]["value"]["target"] = json!("shared#Status");
    assert!(
        render(&model)
            .unwrap()
            .contains("from custom.repo.status import Status")
    );
    let remote = View {
        service: "other#AccountRepository",
        package: "custom.other",
        template: "models/models.ssp",
        ..view(&model, &strategy, &[])
    };
    let mut cache = Cache::new(&model);
    let mut programs = Programs::default();
    let page = cache
        .render(&remote, &mut programs, &Default::default())
        .unwrap();
    assert!(page.contains("from custom.other.status import Status"));
    assert!(page.contains("Status(mapped_value)"));
    assert_eq!(
        cache.enums(&remote, &mut programs).unwrap()[0].0,
        "other/status.py"
    );
    for (class, module) in [
        ("Models", "models_enum"),
        ("Sqlite", "sqlite"),
        ("Postgres", "postgres"),
        ("Class", "class_"),
        ("id", "id"),
    ] {
        let id = format!("shared#{class}");
        model["shapes"][&id] = model["shapes"]["shared#Status"].clone();
        model["shapes"]["demo.db#States"]["value"]["target"] = json!(id);
        assert!(
            render(&model)
                .unwrap()
                .contains(&format!("from custom.repo.{module} import {class}"))
        );
        let v = view(&model, &strategy, &ops);
        let files = Cache::new(&model).enums(&v, &mut programs).unwrap();
        assert_eq!(files[0].0, format!("demo/db/{module}.py"));
        if matches!(module, "sqlite" | "postgres") {
            let settings = json!({"sql":{module:{"enable":true}}});
            let enabled = View {
                settings: &settings,
                ..v
            };
            let files = Cache::new(&model).enums(&enabled, &mut programs).unwrap();
            assert_eq!(files[0].0, format!("demo/db/{module}_enum.py"));
        }
    }
}

#[test]
fn enum_modules_cannot_shadow_packages_from_other_outputs() {
    let model = json!({"smithy":"2.0","shapes":{
        "smithplates.codegen.sql#DerivedStruct":{"type":"structure"},
        "app.db#Item":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},
            "members":{
                "id":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
                "action":{"target":"app.db#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}}
            }},
        "app.db#Action":{"type":"union","members":{"place":{"target":"app.db.region#Region"}}},
        "app.db.region#Region":{"type":"enum","members":{"EAST":{"target":"smithy.api#Unit"}}},
        "app.db#Get":{"type":"operation","input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"app.db#Item"},"traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"app.db#Item"}}},
        "app.db#Parent":{"type":"service","version":"1","operations":[{"target":"app.db#Get"}],"traits":{"smithplates.codegen.sql#sqlService":{}}},
        "app.db.region#Child":{"type":"service","version":"1","operations":[{"target":"app.db#Get"}],"traits":{"smithplates.codegen.sql#sqlService":{}}}
    }});
    let entry =
        |service, dir| json!({"services":[service],"sourceOutputDir":dir,"testOutputDir":"tests"});
    let generate = |outputs| {
        crate::generate(
            &model,
            &json!({"python":{"sql":{"outputs":outputs}}}),
            Path::new("."),
        )
    };
    let parent = entry("Parent", "src");
    let child = entry("Child", "src");
    for entries in [json!([parent, child]), json!([child, parent])] {
        let error = generate(entries).unwrap_err();
        assert!(
            error
                .message
                .contains("region.py' shadows package 'src/app/db/region'"),
            "{error}"
        );
    }
    generate(json!([parent, entry("Child", "other")])).unwrap();
    let settings = json!({
        "python":{"sql":{"outputs":[parent]}},
        "providers":{"extra":{"output":"src","settings":{}}}
    });
    let error = crate::providers::Composition::new(&settings, Path::new("."))
        .unwrap()
        .generate(&model, |_| {
            Ok(vec![("app/db/region/__init__.py".into(), vec![])])
        })
        .unwrap_err();
    assert!(
        error.contains("region.py' shadows package 'src/app/db/region'"),
        "{error}"
    );
}

#[test]
fn union_payload_uses_its_service_timestamp_annotation() {
    let strategy = Strategy::new("python").unwrap();
    let model = json!({"shapes":{
        "demo.db#Job":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"jobs"}},
            "members":{"action":{"target":"demo.db#Action","traits":{"smithplates.codegen.sql#sqlJson":{}}}}},
        "demo.db#Action":{"type":"union","members":{"delay":{"target":"demo.db#Delay"}}},
        "demo.db#Delay":{"type":"structure","members":{"until":{"target":"demo.db#Deadline","traits":{"smithy.api#required":{}}}}},
        "demo.db#Deadline":{"type":"timestamp","traits":{"smithy.api#timestampFormat":"epoch-seconds"}},
        "demo.db#Schedule":{"type":"operation","input":{"target":"demo.db#Delay"}}
    }});
    let ops = ["demo.db#Schedule".to_owned()];
    let mut cache = Cache::new(&model);
    let mut v = View {
        template: "models/models.ssp",
        ..view(&model, &strategy, &ops)
    };
    let sql = Default::default();
    let direct = cache.render(&v, &mut Programs::default(), &sql).unwrap();
    assert!(direct.contains("until: float"));
    assert!(direct.contains("until=_map_json_epoch_seconds("));
    assert!(direct.contains("from datetime import datetime"));
    assert!(!direct.contains("_map_json_timestamp"));
    v.operations = &[];
    let nested = cache.render(&v, &mut Programs::default(), &sql).unwrap();
    assert!(nested.contains("until: datetime"));
    assert!(nested.contains("until=_map_json_timestamp("));
}

#[test]
fn composite_keys_follow_update_fields_and_auto_columns_skip_insert() {
    let strategy = Strategy::new("python").unwrap();
    let model = json!({"shapes": {
        "smithy.api#Integer": {"type":"integer"},
        "smithy.api#String": {"type":"string"},
        "smithy.api#Boolean": {"type":"boolean"},
        "smithy.api#Timestamp": {"type":"timestamp"},
        "demo.db#Item": {"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},
            "members":{
                "id":{"target":"smithy.api#Integer","traits":{
                    "smithplates.codegen.sql#sqlPrimaryKey":{},
                    "smithplates.codegen.sql#sqlAutoIncrement":{}
                }},
                "label":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlColumnIndex":{"index":2}}},
                "key":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
                "count":{"target":"smithy.api#Integer","traits":{"smithy.api#required":{}}},
                "created":{"target":"smithy.api#Timestamp","traits":{"smithplates.codegen.sql#sqlCreatedTimestamp":{}}}
            }
        },
        "demo.db#Insert":{"type":"operation","input":{"target":shapes::DERIVED},"output":{"target":"smithy.api#Integer"},
            "traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"demo.db#Item"}}},
        "demo.db#Edit":{"type":"operation","input":{"target":shapes::DERIVED},"output":{"target":"smithy.api#Boolean"},
            "traits":{"smithplates.codegen.sql#sqlDeriveUpdate":{"targetTable":"demo.db#Item"}}}
    }});
    let v = view(&model, &strategy, &[]);
    let sql = crate::sql_ir::extract(&model, &[]).unwrap();
    let parameters = |op| {
        operations::derive(
            &SqlContext::default().view(&v),
            op,
            sql.queries.get(op),
            &HashMap::new(),
        )
        .unwrap()
        .0
        .parameters
        .into_iter()
        .map(|f| format!("{}: {}", f.name, f.ty))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        parameters("demo.db#Insert"),
        ["key: str", "count: int", "label: str | None"]
    );
    assert_eq!(
        parameters("demo.db#Edit"),
        ["count: int", "label: str | None", "id: int", "key: str"]
    );
}

#[test]
fn ambiguous_relationships_are_rejected_before_rendering() {
    let fk = json!({"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlForeignKey":{"references":"demo.db#User"}}});
    let model = json!({"shapes":{
        "smithy.api#String":{"type":"string"},
        "demo.db#User":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"users"}},
            "members":{"key":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}}}},
        "demo.db#Transfer":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"transfers"}},
            "members":{"id":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},"sender":fk,"recipient":fk}},
        "demo.db#Read":{"type":"operation","input":{"target":shapes::DERIVED},"output":{"target":shapes::DERIVED},
            "traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{
                "targetTable":"demo.db#User","joins":[{"table":"demo.db#Transfer"}]
            }}}
    }});
    let err = crate::sql_ir::extract(&model, &[]).unwrap_err();
    assert!(err.contains("multiple @sqlForeignKey"), "{err}");
}

#[test]
fn nested_enums_use_smithy_paths_and_configured_imports() {
    let strategy = Strategy::new("python").unwrap();
    let model = json!({"shapes":{
        "demo.db#Input":{"type":"structure","members":{"states":{"target":"demo.db#States"}}},
        "demo.db#States":{"type":"list","member":{"target":"demo.db#State"}},
        "demo.db#State":{"type":"enum","members":{
            "Z":{"traits":{"smithy.api#enumValue":"a\"b\\c\r\nd"}},"A":{}
        }},
        "demo.db#Unused":{"type":"intEnum"},
        "demo.db#Failure":{"type":"structure","members":{}},
        "demo.db#Run":{"type":"operation","input":{"target":"demo.db#Input"},"errors":[{"target":"demo.db#Failure"}]}
    }});
    let ops = ["demo.db#Run".to_owned()];
    let v = view(&model, &strategy, &ops);
    let mut cache = Cache::new(&model);
    let mut programs = Programs::default();
    let artifacts = cache.enums(&v, &mut programs).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].0, "demo/db/state.py");
    assert!(
        artifacts[0]
            .1
            .ends_with("    A = \"A\"\n    Z = \"a\\\"b\\\\c\\nd\"\n")
    );
    let protocol = cache
        .render(&v, &mut programs, &Default::default())
        .unwrap();
    assert!(protocol.contains("from custom.repo.state import State"));
    assert!(protocol.contains("from custom.repo.models.class__models import (\n    Failure,"));
    assert!(protocol.contains("states: list[State] | None,"));
    assert!(protocol.contains(") -> Failure: ..."));
}

#[test]
fn shared_tables_keep_service_order_types_and_local_enums() {
    let strategy = Strategy::new("python").unwrap();
    let model = json!({"shapes":{
        "smithy.api#String":{"type":"string"},
        "smithy.api#Timestamp":{"type":"timestamp"},
        "demo.db#Row":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"rows"}},
            "members":{
                "when":{"target":"smithy.api#Timestamp","traits":{"smithy.api#timestampFormat":"epoch-seconds","smithplates.codegen.sql#sqlColumnIndex":{"index":2}}},
                "id":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
                "state":{"target":"demo.db#State"}
            }},
        "demo.db#State":{"type":"enum","members":{"OPEN":{}}},
        "demo.db#Read":{"type":"operation","output":{"target":"demo.db#Row"}},
        "other#Request":{"type":"structure","members":{"value":{"target":"smithy.api#String"}}},
        "other#Run":{"type":"operation","input":{"target":"other#Request"}},
        "other#Bad":{"type":"operation","input":{"target":"other#Missing"}}
    }});
    let read = ["demo.db#Read".to_owned()];
    let run = ["other#Run".to_owned()];
    let local = View {
        template: "models/models.ssp",
        ..view(&model, &strategy, &read)
    };
    let remote = View {
        service: "other#Store",
        operations: &run,
        ..local
    };
    let mut cache = Cache::new(&model);
    let mut programs = Programs::default();
    assert!(cache.enums(&remote, &mut programs).unwrap().is_empty());
    assert_eq!(
        cache.enums(&local, &mut programs).unwrap()[0].0,
        "demo/db/state.py"
    );
    let sql = Default::default();
    let indirect = cache.render(&remote, &mut programs, &sql).unwrap();
    assert!(
        indirect.contains(
            "class Row:\n    id: str\n    state: State | None\n    when: datetime | None"
        )
    );
    assert!(indirect.contains("class Request:"));
    let direct = cache.render(&local, &mut programs, &sql).unwrap();
    assert!(direct.contains("class Row:\n    when: float | None\n    id: str"));
    assert!(!direct.contains("class Request:"));
    assert_eq!(
        cache.render(&remote, &mut programs, &sql).unwrap(),
        indirect
    );
    let bad = ["other#Bad".to_owned()];
    let invalid = View {
        operations: &bad,
        ..remote
    };
    assert_eq!(
        cache.render(&invalid, &mut programs, &sql).unwrap_err(),
        "undefined SQL shape other#Missing"
    );
}
