use super::render;
use crate::{Strategy, View};
use serde_json::{Value, json};
use std::path::Path;

fn bindings(role: &str, shapes: &Value) -> Result<String, String> {
    let operations: Vec<_> = shapes
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, shape)| shape["type"] == "operation")
        .map(|(id, _)| id.clone())
        .collect();
    let view = View {
        model: &json!({"shapes": shapes}),
        language: "python",
        settings: &json!({"http": {"rootNamespace": "app.generated"}}),
        output: &Value::Null,
        service: "test#Api",
        operations: &operations,
        models: &[],
        subject: None,
        tag: None,
        role,
        variant: "",
        template: "operation_bindings.ssp",
        id: "",
        package: "app.generated.test",
        strategy: &Strategy::new("python")?,
        root: Path::new(env!("CARGO_MANIFEST_DIR")),
    };
    crate::external::compare_pages(view, render)
}

#[test]
fn client_merges_errors_and_adds_only_missing_empty_success() {
    let mut shapes = json!({
        "test#Api": {
            "traits": {"smithplates.codegen.http#httpService": {"serialization": "json"}},
            "errors": [{"target": "test#Conflict"}]
        },
        "test#Save": {
            "type": "operation",
            "traits": {"smithy.api#http": {}, "smithplates.codegen.http#emptySuccess": {}},
            "output": {"target": "test#Record"},
            "errors": [{"target": "test#Conflict"}]
        },
        "test#Record": {"type": "structure"},
        "test#Conflict": {
            "type": "structure",
            "traits": {
                "smithy.api#error": "client",
                "smithplates.codegen.http#httpProblem": {"code": 409},
                "smithplates.codegen.http#httpStaticHeader": {"name": "Content-Type", "value": "application/custom"}
            },
            "members": {
                "etag": {"target": "smithy.api#String", "traits": {"smithy.api#httpHeader": "ETag"}}
            }
        }
    });
    let client = bindings("client", &shapes).unwrap();
    assert!(client.contains("from app.generated.smithplates.codegen.http.bindings import"));
    assert!(client.contains("\"Record\", 200, \"application/json\""));
    assert_eq!(client.matches("\"Conflict\"").count(), 1);
    assert!(client.contains(r#"header_bindings=(("etag", "ETag"),)"#));
    assert!(client.contains("\"Content-Type\", \"application/custom\""));
    assert!(!client.contains("application/problem+json"));
    assert!(client.contains("\"__empty__\", 204, None"));
    assert!(!bindings("server", &shapes).unwrap().contains("__empty__"));

    shapes["test#Save"]["traits"]["smithy.api#http"]["code"] = json!(204);
    shapes["test#Save"]["output"]["target"] = json!("smithy.api#Unit");
    assert_eq!(
        bindings("client", &shapes)
            .unwrap()
            .matches("__empty__")
            .count(),
        1
    );
    shapes["test#Conflict"]["traits"]["smithy.api#httpError"] = json!(400);
    assert!(
        bindings("client", &shapes)
            .unwrap_err()
            .contains("conflicting")
    );
}

#[test]
fn client_distinguishes_flattened_empty_model_from_empty_success() {
    let shapes = json!({
        "test#Api": {"traits": {"smithplates.codegen.http#httpService": {}}},
        "test#Read": {
            "type": "operation",
            "traits": {"smithy.api#http": {}, "smithplates.codegen.http#emptySuccess": {}},
            "output": {"target": "test#Wrapper"}
        },
        "test#Wrapper": {"type": "structure", "members": {
            "item": {"target": "test#__empty__", "traits": {"smithy.api#httpPayload": {}}}
        }},
        "test#__empty__": {"type": "structure"}
    });
    let client = bindings("client", &shapes).unwrap();
    assert!(client.contains(r#""test#__empty__", 200, "application/json""#));
    assert!(client.contains(r#""__empty__", 204, None"#));
    let server = bindings("server", &shapes).unwrap();
    assert!(server.contains(r#""__empty__", 200, "application/json""#));
}

#[test]
fn auth_defaults_allow_operation_only_schemes_and_public_websockets() {
    let mut shapes = json!({
        "test#Api": {"traits": {
            "smithplates.codegen.http#httpService": {},
            "smithy.api#httpBearerAuth": {},
            "smithy.api#httpApiKeyAuth": {"in": "query", "name": "token"},
            "smithy.api#auth": ["smithy.api#httpBearerAuth"]
        }},
        "test#Listen": {"type": "operation", "traits": {
            "smithy.api#http": {}, "smithplates.codegen.http#websocket": {}, "smithy.api#auth": []
        }, "output": {"target": "test#Event"}},
        "test#Event": {"type": "union"},
        "test#read": {"type": "operation", "traits": {
            "smithy.api#http": {}, "smithy.api#auth": ["smithy.api#httpApiKeyAuth"], "smithy.api#optionalAuth": {}
        }}
    });
    let client = bindings("client", &shapes).unwrap();
    assert!(!client.contains("def websocket_headers"));
    assert!(client.contains("(\"read\",)"));
    assert!(client.contains("alternatives=(\"smithy.api#noAuth\",)"));
    let server = bindings("server", &shapes).unwrap();
    assert!(server.contains("scheme_ids=(\"smithy.api#httpApiKeyAuth\",)"));
    assert!(!server.contains("smithy.api#noAuth"));
    shapes["test#Listen"]["traits"]
        .as_object_mut()
        .unwrap()
        .remove("smithy.api#auth");
    let client = bindings("client", &shapes).unwrap();
    assert!(client.contains("def websocket_headers"));
    assert!(client.contains("alternatives=(\"smithy.api#httpBearerAuth\",)"));
}

#[test]
fn multiline_auth_prefix_uses_role_specific_literals() {
    let shapes = json!({
        "test#Api": {"traits": {
            "smithplates.codegen.http#httpService": {},
            "smithy.api#httpApiKeyAuth": {"in": "header", "name": "X-Key", "scheme": "a\nb"}
        }}
    });
    let client = bindings("client", &shapes).unwrap();
    let server = bindings("server", &shapes).unwrap();
    assert!(client.contains(r#"prefix="a\nb","#));
    assert!(server.contains("prefix=\"\"\"a\nb\"\"\","));
    for module in [client, server] {
        assert!(module.ends_with("}\n"));
    }
}

#[test]
fn shared_auth_header_requires_distinct_prefixes() {
    let mut shapes = json!({
        "test#Api": {"traits": {
            "smithplates.codegen.http#httpService": {},
            "smithy.api#httpBearerAuth": {},
            "smithy.api#httpApiKeyAuth": {"in": "header", "name": "authorization", "scheme": "Key"}
        }},
        "test#Read": {"type": "operation", "traits": {"smithy.api#http": {}}}
    });
    let client = bindings("client", &shapes).unwrap();
    assert!(client.find("#httpApiKeyAuth").unwrap() < client.find("#httpBearerAuth").unwrap());
    shapes["test#Api"]["traits"]["smithy.api#httpApiKeyAuth"]["scheme"] = json!("BEARER");
    assert!(bindings("server", &shapes).unwrap_err().contains("collide"));
    shapes["test#Read"]["traits"]["smithy.api#auth"] = json!(["smithy.api#httpBearerAuth"]);
    assert!(bindings("server", &shapes).is_ok());
    shapes["test#Read"]["input"] = json!({"target": "test#Input"});
    shapes["test#Input"] = json!({"type": "structure", "members": {
        "key": {"traits": {"smithy.api#httpHeader": "Authorization"}}
    }});
    assert!(
        bindings("client", &shapes)
            .unwrap_err()
            .contains("conflicts")
    );
}

#[test]
fn payload_links_keep_model_identity_and_target_headers() {
    let shapes = json!({
        "test#Api": {"traits": {"smithplates.codegen.http#httpService": {}}},
        "test#Read": {"type": "operation", "traits": {"smithy.api#http": {}}, "output": {"target": "test#Wrapper"}},
        "test#Wrapper": {"type": "structure", "members": {
            "item": {"target": "test#Item", "traits": {"smithy.api#httpPayload": {}}}
        }},
        "test#Item": {"type": "structure", "traits": {
            "smithplates.codegen.http#httpStaticHeader": {"name": "X-Item", "value": "a\"b\\c"}
        }}
    });
    for role in ["client", "server"] {
        let module = bindings(role, &shapes).unwrap();
        assert!(module.contains("\"Item\","));
        assert!(!module.contains("\"Wrapper\""));
        assert!(module.contains(r#"static_headers=(("X-Item", "a\"b\\c"),)"#));
    }
}
