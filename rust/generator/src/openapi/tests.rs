use super::transform;
use serde_json::{Value, json};

#[test]
fn materializes_implied_traits_without_changing_source_or_explicit_values() {
    let model = json!({
        "smithy": "2.0",
        "shapes": {
            "api#Store": {"type": "service", "traits": {
                "smithplates.codegen.http#httpService": {"serialization": "json"}
            }},
            "api#Other": {"type": "service", "traits": {
                "smithplates.codegen.http#httpService": {},
                "aws.protocols#restJson1": {"http": ["h2"]}
            }},
            "api#Plain": {"type": "service"},
            "api#Missing": {"type": "structure", "traits": {
                "smithy.api#error": "client",
                "smithplates.codegen.http#httpProblem": {"title": "Missing", "code": 404}
            }},
            "api#Explicit": {"type": "structure", "traits": {
                "smithplates.codegen.http#httpProblem": {"title": "Missing", "code": 404},
                "smithy.api#httpError": 410
            }},
            "api#NoCode": {"type": "structure", "traits": {
                "smithplates.codegen.http#httpProblem": {"title": "No code"}
            }}
        }
    });
    let source = model.clone();
    let staged = transform(&model, &json!({})).unwrap();
    assert_eq!(model, source);
    assert_eq!(
        staged["shapes"],
        json!({
            "api#Store": {"type": "service", "traits": {"aws.protocols#restJson1": {}}},
            "api#Other": {"type": "service", "traits": {"aws.protocols#restJson1": {"http": ["h2"]}}},
            "api#Plain": {"type": "service"},
            "api#Missing": {"type": "structure", "traits": {
                "smithy.api#error": "client", "smithy.api#httpError": 404
            }},
            "api#Explicit": {"type": "structure", "traits": {"smithy.api#httpError": 410}},
            "api#NoCode": {"type": "structure"}
        })
    );
    assert_eq!(transform(&staged, &json!({})).unwrap(), staged);
}

#[test]
fn strips_only_applied_codegen_traits_and_preserves_documents_and_order() {
    let document: Value = serde_json::from_str(
        r##"{"traits":{"smithplates.codegen.http#omitUnset":{}},"value":98765432109876543210987654321}"##,
    ).unwrap();
    let mut model = json!({
        "smithy": "2.0",
        "metadata": {"example": document},
        "shapes": {
            "smithplates.codegen.http#httpService": {
                "type": "structure", "traits": {"smithy.api#trait": {"selector": "service"}}
            },
            "api#Stream": {"type": "operation", "traits": {
                "smithplates.codegen.http#websocket": {},
                "smithy.api#tags": ["pets"],
                "other#omitUnset": {},
                "other#document": document
            }},
            "api#Store": {"type": "service", "traits": {
                "smithplates.codegen.http#httpCookieAuth": {"name": "session"}
            }},
            "api#Input": {"type": "structure", "members": {
                "body": {"target": "smithy.api#Blob", "traits": {"smithy.api#httpPayload": {}}},
                "other": {"target": "smithy.api#String"}
            }}
        }
    });
    let expected = model.to_string();
    let shapes = &mut model["shapes"];
    for name in ["emptySuccess", "omitUnset", "httpService", "httpProblem"] {
        shapes["api#Stream"]["traits"][format!("smithplates.codegen.http#{name}")] = json!({});
    }
    shapes["api#Store"]["traits"]["smithplates.codegen.http#optionalRouteGroups"] = json!({});
    shapes["api#Store"]["traits"]["smithplates.codegen.http#nativeResponses"] = json!({});
    shapes["api#Input"]["traits"] = json!({
        "smithplates.codegen.http#httpStaticHeader": {"name": "X-Test", "value": "1"},
        "smithplates.codegen.http#modelPolicy": {"strictTypes": true}
    });
    let members = &mut shapes["api#Input"]["members"];
    members["body"]["traits"]["smithplates.codegen.http#signedBy"] = json!("sig");
    members["other"]["traits"] = json!({
        "smithplates.codegen.http#explicitNull": {},
        "smithplates.codegen.http#jsonRoot": {}
    });
    shapes["api#Input$file"] = json!({
        "type": "apply", "traits": {"smithplates.codegen.http#multipartFile": "filename"}
    });
    assert_eq!(transform(&model, &json!({})).unwrap().to_string(), expected);
}

#[test]
fn repeated_projection_preserves_all_error_statuses() {
    for code in 400..=599 {
        let source = json!({"shapes": {"api#Problem": {"type": "structure", "traits": {
            "smithplates.codegen.http#httpProblem": {"title": "Problem", "code": code}
        }}}});
        let once = transform(&source, &json!({})).unwrap();
        assert_eq!(
            once["shapes"]["api#Problem"]["traits"]["smithy.api#httpError"],
            code
        );
        assert_eq!(transform(&once, &json!({})).unwrap(), once);
    }
}

#[test]
fn reports_invalid_input_before_publication() {
    let empty = json!({"smithy": "2.0", "shapes": {}});
    assert_eq!(transform(&empty, &json!({})).unwrap(), empty);
    assert!(transform(&empty, &Value::Null).is_err());
    assert!(transform(&json!({"shapes": []}), &json!({})).is_err());
    for code in [json!("404"), json!(400.5), json!(2147483648_i64)] {
        let model = json!({"shapes": {"api#Problem": {"type": "structure", "traits": {
            "smithplates.codegen.http#httpProblem": {"code": code}
        }}}});
        let error = transform(&model, &json!({})).unwrap_err();
        assert!(error.contains("api#Problem") && error.contains("@httpProblem.code"));
    }
    let model = json!({"shapes": {"api#Input": {"type": "structure", "members": {
        "body": {"traits": false}
    }}}});
    assert!(
        transform(&model, &json!({}))
            .unwrap_err()
            .contains("api#Input$body")
    );
}
