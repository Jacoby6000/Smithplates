use super::{PROBLEM, render};
use crate::{Strategy, View, model};
use serde_json::{Value, json};
use std::path::Path;

fn sample() -> Value {
    json!({
        "demo#Service": {
            "type":"service", "version":"v1", "operations":[{"target":"demo#Send"}],
            "traits":{"smithplates.codegen.http#httpService":{}}
        },
        "demo#Send": {
            "type":"operation", "input":{"target":"demo#Input"}, "output":{"target":"demo#Output"},
            "traits":{"smithy.api#tags":["send"], "smithy.api#http":{"method":"POST","uri":"/send","code":202}}
        },
        "demo#Input":{"type":"structure","members":{}},
        "demo#Output":{"type":"structure","members":{"item":{"target":"smithy.api#String"}}}
    })
}

fn generate(shapes: &Value, output: Value, template: &str) -> Result<String, String> {
    let model = model::normalize(&json!({"smithy":"2.0","shapes":shapes}))?;
    let services = model::services(&model, model::HTTP)?;
    let selected = model::select(&model, &services, &output);
    let service = &selected[0];
    let view = View {
        model: &model,
        language: "rust",
        settings: &json!({"http":{"client":{}}}),
        output: &output,
        service: &service.id,
        operations: &service.operations,
        models: &model::reachable(&model, &selected, false)?,
        subject: None,
        tag: None,
        role: if template == "client.ssp" {
            "client"
        } else {
            "models"
        },
        variant: "reqwest",
        template,
        id: "",
        package: "",
        strategy: &Strategy::new("rust")?,
        root: Path::new(env!("CARGO_MANIFEST_DIR")),
    };
    crate::external::compare_pages(view, render)
}

fn reject(shapes: &Value, diagnostic: &str) {
    for template in ["client.ssp", "models/models.ssp"] {
        let error = generate(shapes, json!({}), template).unwrap_err();
        assert!(error.contains(diagnostic), "expected {diagnostic}: {error}");
    }
}

#[test]
fn service_selection_and_unreachable_shapes() {
    let mut shapes = sample();
    shapes["demo#Other"] = shapes["demo#Service"].clone();
    shapes["demo#Unused"] = json!({"type":"blob"});
    reject(&shapes, "exactly one service");
    for selector in ["Service", "demo#Service"] {
        let client = generate(&shapes, json!({"services":[selector]}), "client.ssp").unwrap();
        assert!(client.contains("\"demo#Service\""));
    }
}

#[test]
fn unsupported_nested_types_traits_and_recursion() {
    let mut shapes = sample();
    shapes["demo#Output"]["members"]["item"]["target"] = "demo#Items".into();
    shapes["demo#Items"] = json!({"type":"list","member":{"target":"demo#Value"}});
    for kind in [
        "blob",
        "timestamp",
        "bigDecimal",
        "bigInteger",
        "float",
        "double",
        "intEnum",
        "byte",
        "short",
        "set",
    ] {
        shapes["demo#Value"] = json!({"type":kind, "member":{"target":"smithy.api#String"}});
        reject(&shapes, "unsupported");
    }
    shapes["demo#Value"] = json!({"type":"string"});
    for unsupported in [
        "httpQueryParams",
        "httpPrefixHeaders",
        "httpResponseCode",
        "streaming",
        "sparse",
        "default",
        "timestampFormat",
        "mediaType",
        "length",
        "range",
        "pattern",
        "uniqueItems",
        "httpChecksumRequired",
        "enum",
    ] {
        shapes["demo#Items"]["member"]["traits"] = json!({format!("smithy.api#{unsupported}"):{}});
        reject(&shapes, unsupported);
    }
    shapes["demo#Items"]["member"] = json!({"target":"demo#Output"});
    reject(&shapes, "recursive");
}

#[test]
fn transport_exclusions_and_status_range() {
    let mut shapes = sample();
    for path in ["/{id+}", "/send?literal=true", "/%20"] {
        shapes["demo#Send"]["traits"]["smithy.api#http"]["uri"] = path.into();
        reject(&shapes, "URI queries/percent escapes");
    }
    shapes["demo#Send"]["traits"]["smithplates.codegen.http#websocket"] = json!({});
    shapes["demo#Send"]["traits"]["smithy.api#http"]["uri"] = "/send".into();
    reject(&shapes, "WebSockets");
    let mut shapes = sample();
    shapes["demo#Send"]["traits"]["smithy.api#http"]["code"] = 99.into();
    reject(&shapes, "HTTP status code 99");
    shapes["demo#Send"]["traits"]["smithy.api#http"]["code"] = 200.into();
    shapes["demo#Input"]["members"]["body"] = json!({
        "target":"demo#Output","traits":{"smithy.api#httpPayload":{}}
    });
    reject(&shapes, "raw @httpPayload");
    shapes["demo#Input"]["members"]["body"]["traits"] = json!({
        "smithy.api#httpPayload":{},"smithy.api#nestedProperties":{},
        "smithplates.codegen.http#signedBy":"signature"
    });
    reject(&shapes, "@signedBy");
}

#[test]
fn header_only_output_uses_aliased_scalars_and_json_keys() {
    let mut shapes = sample();
    shapes["demo#Count"] = json!({"type":"long"});
    shapes["demo#Output"]["members"] = json!({
        "count":{"target":"demo#Count","traits":{"smithy.api#httpHeader":"X-Count","smithy.api#jsonName":"total"}}
    });
    let client = generate(&shapes, json!({}), "client.ssp").unwrap();
    assert!(client.contains(r#"[("total", "X-Count", "long")], &[], true"#));
    shapes["demo#Count"] = json!({"type":"list","member":{"target":"smithy.api#Long"}});
    reject(&shapes, "response headers must be");
    shapes["demo#Output"]["members"] = json!({});
    shapes["demo#Input"]["members"]["count"] = json!({
        "target":"demo#Count","traits":{"smithy.api#httpHeader":"X-Count"}
    });
    reject(&shapes, "only scalar labels/headers");
}

#[test]
fn collisions_after_naming_and_disambiguation() {
    let mut shapes = sample();
    shapes["demo#Input"]["members"] = json!({
        "userId":{"target":"smithy.api#String"}, "user_id":{"target":"smithy.api#String"}
    });
    reject(&shapes, "duplicate Rust member");
    shapes["demo#Input"]["members"] = json!({"x":{"target":"other#Output"}});
    shapes["other#Output"] = json!({"type":"structure"});
    reject(&shapes, "duplicate flat model name");
    shapes["demo#Input"]["members"] = json!({});
    for id in ["demo#Transport", "demo#TransportOperation"] {
        shapes[id] = shapes["demo#Send"].clone();
        shapes["demo#Service"]["operations"]
            .as_array_mut()
            .unwrap()
            .push(json!({"target":id}));
    }
    reject(&shapes, "duplicate operation error name");
}

#[test]
fn input_binding_order_and_auth_conflicts() {
    let mut shapes = sample();
    shapes["demo#Send"]["traits"]["smithy.api#http"]["uri"] = "/{b}/{a}".into();
    shapes["demo#Input"]["members"] = json!({
        "q":{"target":"smithy.api#Boolean","traits":{"smithy.api#httpQuery":"filter"}},
        "a":{"target":"smithy.api#String","traits":{"smithy.api#httpLabel":{}}},
        "b":{"target":"smithy.api#Long","traits":{"smithy.api#httpLabel":{},"smithy.api#jsonName":"b-id"}},
        "h":{"target":"smithy.api#String","traits":{"smithy.api#httpHeader":"X-Token"}}
    });
    let key = "smithy.api#httpApiKeyAuth";
    shapes["demo#Service"]["traits"][key] = json!({"name":"token","in":"query"});
    let client = generate(&shapes, json!({}), "client.ssp").unwrap();
    assert!(client.contains("requires_auth: true"));
    assert!(client.contains("location: \"query\", name: \"token\""));
    let positions = [
        "Header(\"h\"",
        "Label(\"b-id\"",
        "Label(\"a\"",
        "Query(\"q\"",
    ]
    .map(|s| client.find(s).unwrap());
    assert!(positions.is_sorted());
    shapes["demo#Service"]["traits"][key]["name"] = "filter".into();
    reject(&shapes, "authentication conflicts");
    shapes["demo#Service"]["traits"][key] = json!({"name":"x-token","in":"header"});
    reject(&shapes, "authentication conflicts");
    shapes["demo#Send"]["traits"]["smithy.api#auth"] = json!(["smithy.api#httpDigestAuth"]);
    reject(&shapes, "unsupported or unconfigured");
}

#[test]
fn response_wrappers_rejected_in_all_roles() {
    for role in ["success", "demo#Send", "demo#Service"] {
        let mut shapes = sample();
        shapes["demo#Wrapper"] = json!({
            "type":"structure",
            "members":{
                "header":{"target":"smithy.api#Long","traits":{"smithy.api#httpHeader":"X-Number"}},
                "body":{"target":"demo#Output","traits":{"smithy.api#httpPayload":{}}}
            }
        });
        if role == "success" {
            shapes["demo#Send"]["output"]["target"] = "demo#Wrapper".into();
            shapes["demo#Wrapper"]["members"]["body"]["traits"]["smithy.api#nestedProperties"] =
                json!({});
        } else {
            shapes[role]["errors"] = json!([{"target":"demo#Wrapper"}]);
            shapes["demo#Wrapper"]["traits"] =
                json!({"smithy.api#error":"client","smithy.api#httpError":400});
        }
        reject(&shapes, "response payload wrappers are unsupported");
    }
}

#[test]
fn merged_errors_problem_fields_and_status_checks() {
    let mut shapes = sample();
    shapes["demo#Problem"] = json!({
        "type":"structure",
        "traits":{"smithy.api#error":"client", (PROBLEM):{"code":404,"type":"urn:missing","title":"Missing"}},
        "members":{"message":{"target":"smithy.api#String"}}
    });
    for owner in ["demo#Send", "demo#Service"] {
        shapes[owner]["errors"] = json!([{"target":"demo#Problem"}]);
    }
    let client = generate(&shapes, json!({}), "client.ssp").unwrap();
    assert_eq!(client.matches("404 =>").count(), 1);
    assert!(client.contains("application/problem+json"));
    shapes["demo#Problem"]["traits"]["smithy.api#httpError"] = 400.into();
    reject(&shapes, "different status codes");
    shapes["demo#Problem"]["traits"]["smithy.api#httpError"] = 404.into();
    shapes["demo#Send"]["traits"]["smithy.api#http"]["code"] = 404.into();
    reject(&shapes, "uniquely identify");
    shapes["demo#Send"]["traits"]["smithy.api#http"]["code"] = 200.into();
    for key in [
        "type",
        "title",
        "status",
        "detail",
        "instance",
        "http_problem",
    ] {
        shapes["demo#Problem"]["members"]["message"]["traits"]["smithy.api#jsonName"] = key.into();
        reject(&shapes, "conflicts with the shared problem");
    }
}

#[test]
fn serde_literals_enum_order_and_keyword_remaps() {
    let mut shapes = sample();
    shapes["demo#Output"]["members"] = json!({"type":{"target":"demo#Kind"}});
    shapes["demo#Kind"] = json!({"type":"enum","members":{
        "ZED":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"\"\\\t\r\n\u{7}\0é"}},
        "ABC":{"target":"smithy.api#Unit"}
    }});
    let text = generate(&shapes, json!({}), "models/models.ssp").unwrap();
    assert!(text.contains("pub type_: Option<Kind>"));
    assert!(text.contains(r#"rename = "\"\\\t\r\n\u{7}\u{0}é""#));
    assert!(text.find("Abc,").unwrap() < text.find("Zed,").unwrap());
}
