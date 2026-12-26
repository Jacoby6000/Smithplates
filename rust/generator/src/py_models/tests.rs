use super::*;
use crate::{Strategy, model};
use serde_json::json;
use std::path::Path;

fn generate(shapes: Value, http: Value, id: &str) -> Result<String, String> {
    let model = model::normalize(&json!({"smithy":"2.0", "shapes": shapes}))?;
    let strategy = Strategy::new("python")?;
    let models: Vec<_> = model["shapes"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(id, s)| {
            !id.starts_with("smithy.api#")
                && matches!(
                    s["type"].as_str(),
                    Some("structure" | "union" | "enum" | "intEnum")
                )
        })
        .map(|(id, _)| id.clone())
        .collect();
    let template = match model["shapes"][id]["type"].as_str() {
        Some("union") => "models/union.ssp",
        Some("enum" | "intEnum") => "models/enum.ssp",
        _ => "models/structure.ssp",
    };
    render(&View {
        model: &model,
        language: "python",
        settings: &json!({"http":http}),
        output: &Value::Null,
        service: "test#Api",
        operations: &["test#Post".into()],
        models: &models,
        subject: Some(id),
        tag: None,
        role: "models",
        variant: "",
        template,
        id: "",
        package: "",
        strategy: &strategy,
        root: Path::new("."),
    })
}

#[test]
fn presence_and_model_policy_apply_to_both_roles() {
    let shapes = json!({
        "test#Post":{"type":"operation","input":{"target":"test#Item"}},
        "test#Item":{"type":"structure","traits":{"smithplates.codegen.http#modelPolicy":{
            "unknownFields":"forbid","strictTypes":true,"finiteNumbers":true
        }},"members":{
            "count":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.http#explicitNull":{},"smithy.api#jsonName":"item-count"}},
            "label":{"target":"smithy.api#String","traits":{"smithy.api#required":{},"smithplates.codegen.http#explicitNull":{}}},
            "description":{"target":"smithy.api#String"}
        }}
    });
    let client = generate(shapes.clone(), json!({"client":{}}), "test#Item").unwrap();
    let server = generate(
        shapes,
        json!({"server":{"validation":{"extra_fields":"allow"}}}),
        "test#Item",
    )
    .unwrap();
    for text in [&client, &server] {
        assert!(text.contains(
            r#"class Item(BaseModel, strict=True, allow_inf_nan=False, extra="forbid"):"#
        ));
        assert!(text.contains(r#"count: int | None = Field(..., alias="item-count")"#));
        assert!(text.contains("label: str | None = Field(...)"));
        assert!(text.contains("description: str | None = Field(default=None)"));
    }
    assert!(!client.contains("_SmithplatesRequest"));
    assert!(server.contains("class _SmithplatesRequest(Item, defer_build=True):"));
    assert!(server.contains(
        r#"count: Annotated[int, Field(strict=True)] | None = Field(..., alias="item-count")"#
    ));
}

#[test]
fn signed_inputs_keep_numeric_checks_with_coercion_enabled() {
    let shapes = json!({
        "test#Post":{"type":"operation","input":{"target":"test#Envelope"}},
        "test#Envelope":{"type":"structure","members":{
            "proof":{"target":"smithy.api#String","traits":{"smithy.api#httpHeader":"Proof"}},
            "body":{"target":"test#Body","traits":{"smithy.api#httpPayload":{},"smithplates.codegen.http#signedBy":"proof"}}
        }},
        "test#Body":{"type":"structure","traits":{"smithplates.codegen.http#modelPolicy":{"unknownFields":"allow"}},
            "members":{"values":{"target":"test#Values"},"metadata":{"target":"smithy.api#Document"}}},
        "test#Values":{"type":"list","member":{"target":"smithy.api#Double"},"traits":{"smithy.api#sparse":{}}}
    });
    let http = json!({"rootNamespace":"app.multi","modelsPackageName":"app.types",
        "server":{"validation":{"extra_fields":"forbid","strict":false}}});
    let envelope = generate(shapes.clone(), http.clone(), "test#Envelope").unwrap();
    assert!(envelope.contains("from app.types.body import Body"));
    assert!(!envelope.contains("_SmithplatesRequest"));
    let body = generate(shapes, http, "test#Body").unwrap();
    assert!(body.contains(
        "from app.multi.smithplates.codegen.http import request_validation as _validation"
    ));
    assert!(body.contains("_validation.SignedExtras, defer_build=True"));
    assert!(body.contains("list[Annotated[float, Field(allow_inf_nan=False)] | None] | None"));
    assert!(body.contains("_validation.document_numbers"));
}

#[test]
fn variant_names_reserve_imports_and_recursive_requests() {
    let shapes = json!({
        "test#Post":{"type":"operation","input":{"target":"test#Body"}},
        "test#Body":{"type":"structure","members":{"value":{"target":"test#Choice"}}},
        "test#Choice":{"type":"union","members":{
            "item":{"target":"test#ChoiceItem"},
            "class":{"target":"smithy.api#String","traits":{"smithy.api#jsonName":"type"}}
        }},
        "test#ChoiceItem":{"type":"structure","members":{
            "child":{"target":"test#ChoiceItem"},"count":{"target":"smithy.api#Integer"},
            "value":{"target":"test#_SmithplatesRequest"}
        }},
        "test#_SmithplatesRequest":{"type":"structure","members":{}}
    });
    let http = json!({"server":{}});
    let union = generate(shapes.clone(), http.clone(), "test#Choice").unwrap();
    assert!(union.ends_with("validate_python(value)\n"));
    assert!(union.contains("from generated.test.choice_item import ChoiceItem as ChoiceItemShape"));
    assert!(union.contains("import _SmithplatesRequest_ as _InputChoiceItemShape"));
    assert!(union.contains("field_class: Annotated["));
    assert!(union.contains(r#"Field(alias="type")"#));
    assert!(union.contains("_SmithplatesRequest_ = _InputChoiceItem | ChoiceClass"));
    let item = generate(shapes, http, "test#ChoiceItem").unwrap();
    assert!(item.contains("child: _SmithplatesRequest_ | None = Field(default=None)"));
}

#[test]
fn explicit_problem_members_override_trait_defaults() {
    let shapes = json!({"test#Issue":{"type":"structure","traits":{
        "smithy.api#error":"client",
        "smithplates.codegen.http#httpProblem":{"code":400,"type":"about:blank","title":"Invalid","detail":"Explain"}
    },"members":{"detail":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}}}});
    let source = generate(
        shapes,
        json!({"rootNamespace":"","client":{}}),
        "test#Issue",
    )
    .unwrap();
    assert!(source.contains("from smithplates.codegen.http.http_problem import HttpProblem"));
    assert!(source.contains("class Issue(HttpProblem):"));
    assert!(source.contains(r#"type: str | None = Field(default="about:blank")"#));
    assert!(source.contains("detail: str = Field(...)"));
    assert!(!source.contains("Explain"));
}
