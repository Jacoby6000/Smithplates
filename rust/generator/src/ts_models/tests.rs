use super::render;
use crate::{Strategy, View};
use serde_json::{Value, json};
use std::path::Path;

fn generate(shapes: &Value, id: &str, http: Value) -> Result<String, String> {
    let template = match shapes[id]["type"].as_str() {
        Some("enum" | "intEnum") => "models/enum.ssp",
        Some("union") => "models/union.ssp",
        _ => "models/structure.ssp",
    };
    let view = View {
        model: &json!({"shapes": shapes}),
        language: "typescript",
        settings: &json!({"http": http}),
        output: &Value::Null,
        service: "api#Service",
        operations: &["api#Read".into()],
        models: &[],
        subject: Some(id),
        tag: None,
        role: "models",
        variant: "fetch",
        template,
        id: "",
        package: "",
        strategy: &Strategy::new("typescript")?,
        root: Path::new(env!("CARGO_MANIFEST_DIR")),
    };
    crate::external::compare_pages(view, render)
}

#[test]
fn enum_values_are_sorted_by_smithy_name_and_escaped_once() {
    let shapes = json!({
        "api#Text": {"type":"enum","members":{
            "Z":{"target":"smithy.api#Unit"},
            "A":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"a\"\\\r\nb\rc\n"}}
        }},
        "api#Priority": {"type":"intEnum","members":{
            "LOW":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":-1}},
            "HIGH":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":10}}
        }}
    });
    let text = generate(&shapes, "api#Text", json!({})).unwrap();
    assert!(text.contains("  A = \"a\\\"\\\\\\nb\\nc\\n\",\n  Z = \"Z\",\n"));
    let priority = generate(&shapes, "api#Priority", json!({})).unwrap();
    assert!(priority.contains("  HIGH = 10,\n  LOW = -1,\n"));
    assert!(priority.contains("serializePriority(value: Priority): Priority"));
}

#[test]
fn union_aliases_avoid_variants_and_later_imports_even_in_collections() {
    let shapes = json!({
        "api#Choice":{"type":"union","members":{
            "byID":{"target":"api#ById"},
            "other":{"target":"b#ChoiceByIDShape"},
            "last":{"target":"c#ChoiceByID"},
            "again":{"target":"a#ChoiceByID"}
        }},
        "api#ById":{"type":"map","key":{"target":"api#Key"},"value":{"target":"api#Items"}},
        "api#Key":{"type":"string"},
        "api#Items":{"type":"list","member":{"target":"a#ChoiceByID"}},
        "a#ChoiceByID":{"type":"structure"},
        "b#ChoiceByIDShape":{"type":"structure"},
        "c#ChoiceByID":{"type":"structure"}
    });
    let result = generate(&shapes, "api#Choice", json!({"rootNamespace":"app.models"})).unwrap();
    assert_eq!(result.matches("import {").count(), 3);
    assert!(result.contains(
        "import { ChoiceByID as ChoiceByIDShapeShape } from \"app/models/a/choiceById\";"
    ));
    assert!(result.contains("byID: Record<string, ChoiceByIDShapeShape[]>;"));
    assert!(result.contains("last: ChoiceByIDShapeShapeShape;"));
    assert!(result.contains("again: ChoiceByIDShapeShape;"));
    assert!(result.contains("ChoiceByID | ChoiceOther | ChoiceLast | ChoiceAgain;"));
}

#[test]
fn structure_keeps_wire_fields_in_order_and_imports_direct_models_once() {
    let shapes = json!({
        "api#Thing":{"type":"structure","members":{
            "package":{"target":"api#State","traits":{"smithy.api#required":{},"smithy.api#jsonName":"key"}},
            "also":{"target":"api#State"},
            "parent":{"target":"api#Thing"},
            "at":{"target":"api#Time","traits":{"smithy.api#required":{},"smithy.api#default":0}},
            "text":{"target":"api#Time","traits":{"smithy.api#timestampFormat":"http-date"}},
            "times":{"target":"api#Times"}
        }},
        "api#State":{"type":"enum"},
        "api#Time":{"type":"timestamp","traits":{"smithy.api#timestampFormat":"epoch-seconds"}},
        "api#Times":{"type":"list","member":{"target":"api#Time"}}
    });
    let result = generate(
        &shapes,
        "api#Thing",
        json!({"modelsPackageName":"common.models"}),
    )
    .unwrap();
    assert_eq!(result.matches("import {").count(), 1);
    assert!(result.contains("import { State } from \"common.models.state\";"));
    assert!(result.contains("  package: State;\n  also?: State | null;\n  parent?: Thing | null;"));
    assert!(
        result
            .contains("  at?: number | null;\n  text?: string | null;\n  times?: string[] | null;")
    );
}

#[test]
fn problem_defaults_follow_error_bindings_across_services() {
    let mut shapes = json!({
        "api#Read":{"type":"operation","errors":[{"target":"api#Missing"}]},
        "api#Missing":{"type":"structure","traits":{
            "smithy.api#error":"client","smithy.api#httpError":404,
            "smithplates.codegen.http#httpProblem":{"title":"Missing","detail":"Gone"}
        },"members":{"title":{"target":"api#Text","traits":{"smithy.api#required":{}}}}},
        "api#Text":{"type":"string"}
    });
    let result = generate(&shapes, "api#Missing", json!({"rootNamespace":"org.api"})).unwrap();
    assert!(result.contains("from \"org/api/smithplates/codegen/http/httpProblem\""));
    assert!(result.contains("extends HttpProblem {\n  type?: string | null;\n  detail?: string | null;\n  title: string;"));
    shapes["api#Read"]["errors"] = json!([]);
    let nested = generate(&shapes, "api#Missing", json!({})).unwrap();
    assert!(!nested.contains("HttpProblem"));
    shapes["other#Service"] = json!({
        "type":"service", "traits":{"smithplates.codegen.http#httpService":{}},
        "errors":[{"target":"api#Missing"}]
    });
    shapes["api#Missing"]["traits"]["smithplates.codegen.http#httpProblem"]["detail"] = json!("");
    let second = generate(&shapes, "api#Missing", json!({})).unwrap();
    assert!(second.contains("extends HttpProblem"));
    assert!(!second.contains("detail?:"));
}

#[test]
fn invalid_targets_fail_with_member_context() {
    let mut shapes = json!({
        "api#Packet":{"type":"structure","members":{"data":{"target":"api#Rows"}}}
    });
    let error = generate(&shapes, "api#Packet", json!({})).unwrap_err();
    assert!(error.contains("api#Packet$data: undefined shape 'api#Rows'"));
    shapes["api#Rows"] = json!({"type":"list","member":{"target":"api#Rows"}});
    assert!(
        generate(&shapes, "api#Packet", json!({}))
            .unwrap_err()
            .contains("cyclic collection")
    );
}
