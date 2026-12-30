use super::*;
use crate::{Strategy, model};
use serde_json::json;
use std::path::Path;

fn shapes() -> Value {
    json!({
        "sample#Api": {
            "type": "service", "version":"2", "operations": [{"target":"sample#Receive"}],
            "traits":{"smithplates.codegen.http#httpService":{}, "smithy.api#httpBearerAuth":{}}
        },
        "sample#Receive": {
            "type":"operation","input":{"target":"sample#Input"},"output":{"target":"shared#Reply"},
            "traits":{"smithy.api#tags":["inbox"],"smithy.api#optionalAuth":{},
                "smithy.api#http":{"method":"POST","uri":"/inbox/{auth}","code":201}}
        },
        "sample#Input": {"type":"structure","members":{
            "auth":{"target":"smithy.api#String","traits":{"smithy.api#httpLabel":{},"smithy.api#required":{}}},
            "body":{"target":"smithy.api#Integer","traits":{"smithy.api#required":{},"smithy.api#httpPayload":{}}}
        }},
        "shared#Reply":{"type":"structure","members":{}}
    })
}

fn generate(shapes: &Value, settings: &Value, template: &str) -> String {
    let model = model::normalize(&json!({"smithy":"2.0","shapes":shapes})).unwrap();
    let services = model::services(&model, model::HTTP).unwrap();
    let models = model::reachable(&model, &services, false).unwrap();
    render(
        &View {
            model: &model,
            language: "python",
            settings,
            output: &Value::Null,
            service: "sample#Api",
            operations: &["sample#Receive".into()],
            models: &models,
            subject: None,
            tag: Some("inbox"),
            role: "server",
            variant: "fastapi",
            template,
            id: "",
            package: "server.v2",
            strategy: &Strategy::python_http(&model).unwrap(),
            root: Path::new("."),
        },
        &mut Cache::new(&model),
        &mut Programs::default(),
    )
    .unwrap()
}

#[test]
fn module_attributes_in_nested_inputs_and_errors_use_model_classes() {
    let mut model = shapes();
    model["sample#Receive"]["traits"]["smithy.api#http"]["uri"] = json!("/inbox");
    model["sample#Receive"]["input"] = json!({"target":"sample#__name__"});
    model["sample#__name__"] = json!({"type":"structure","members":{
        "body":{"target":"shared#Reply","traits":{
            "smithy.api#httpPayload":{}, "smithy.api#nestedProperties":{}
        }}
    }});
    model["sample#__file__"] = json!({"type":"structure","members":{},"traits":{
        "smithy.api#error":"client","smithy.api#httpError":400
    }});
    for id in ["sample#Api", "sample#Receive"] {
        model[id]["errors"] = json!([{"target":"sample#__file__"}]);
    }
    let render = |template| generate(&model, &json!({}), template);
    let protocol = render("fastapi/route_group_protocol.ssp");
    assert!(protocol.contains("__name__: Model__name__"));
    assert!(protocol.contains("-> Reply | Model__file__:"));
    let routes = render("fastapi/route_group_routes.ssp");
    assert!(routes.contains("from generated.sample.__name__ import Model__name__"));
    assert!(routes.contains("__name__=Model__name__("));
    let exceptions = render("api_exceptions.ssp");
    assert!(exceptions.contains("from generated.sample.__file__ import Model__file__"));
    assert!(exceptions.contains("payload: Model__file__ | None"));
}

#[test]
fn route_groups_keep_their_own_request_imports() {
    let projection = json!({"smithy":"2.0","shapes":{
        "sample#Api":{"type":"service","version":"1","traits":{(model::HTTP):{}},
            "operations":[{"target":"sample#Create"},{"target":"sample#Save"}]},
        "sample#Create":{"type":"operation","input":{"target":"sample#CreateInput"},"traits":{
            "smithy.api#tags":["create"],"smithy.api#http":{"method":"POST","uri":"/create"}}},
        "sample#Save":{"type":"operation","input":{"target":"sample#SaveInput"},"traits":{
            "smithy.api#tags":["save"],"smithy.api#http":{"method":"POST","uri":"/save"}}},
        "sample#CreateInput":{"type":"structure","members":{"amount":{"target":"smithy.api#Integer"}}},
        "sample#SaveInput":{"type":"structure","members":{"count":{"target":"smithy.api#Integer"}}}
    }});
    let settings = json!({"python":{"http":{"server":{},"outputs":[
        {"sourceOutputDir":"src","testOutputDir":"tests"}
    ]}}});
    let files = crate::generate(&projection, &settings, Path::new("."))
        .unwrap()
        .artifacts;
    for (group, other) in [("Create", "Save"), ("Save", "Create")] {
        let path = format!("src/sample/api/apis/{}_api.py", group.to_lowercase());
        let routes = std::str::from_utf8(&files[Path::new(&path)]).unwrap();
        assert!(
            routes.contains(&format!("_SmithplatesRequest as _Input{group}Input")),
            "{routes}"
        );
        assert!(!routes.contains(&format!("{other}Input")), "{routes}");
    }
}

#[test]
fn shared_operations_resolve_auth_per_service() {
    let mut shapes = shapes();
    shapes["sample#Guest"] = shapes["sample#Api"].clone();
    shapes["sample#Guest"]["traits"] = json!({(model::HTTP):{}});
    let projection = json!({"smithy":"2.0","shapes":shapes});
    let settings = json!({"python":{"http":{"server":{},"outputs":[
        {"sourceOutputDir":"src","testOutputDir":"tests"}
    ]}}});
    let files = crate::generate(&projection, &settings, Path::new("."))
        .unwrap()
        .artifacts;
    for (service, auth) in [("api", true), ("guest", false)] {
        let path = format!("src/sample/{service}/apis/inbox_api.py");
        let routes = std::str::from_utf8(&files[Path::new(&path)]).unwrap();
        assert_eq!(
            routes.contains("auth_ = await authenticate_optional_request("),
            auth
        );
    }
}

#[test]
fn custom_packages_and_per_signal_telemetry() {
    let mut settings = json!({"openTelemetry":{"enabled":true},"http":{
        "rootNamespace":"app","modelsPackageName":"domain.types",
        "server":{"openTelemetry":{"traces":false},"validation":{"strict":false}}
    }});
    let output = generate(&shapes(), &settings, "fastapi/route_group_routes.ssp");
    assert!(output.contains("from app.smithplates.codegen import _otel_server"));
    assert!(output.contains("from server.v2.api.app_services import"));
    assert!(output.contains("from domain.types.reply import Reply"));
    assert!(output.contains("traces=False, metrics=True"));
    assert!(output.contains("auth_ = await authenticate_optional_request("));
    assert!(!output.contains("_otel_server.handler("));
    assert!(!output.contains("strict=True"));
    settings["http"]["server"]["openTelemetry"]["metrics"] = json!(false);
    let disabled = generate(&shapes(), &settings, "fastapi/route_group_routes.ssp");
    assert!(!disabled.contains("_otel_server"));
}

#[test]
fn websocket_excludes_rest_and_preserves_auth_label() {
    let mut model = shapes();
    let traits = &mut model["sample#Receive"]["traits"];
    traits["smithplates.codegen.http#websocket"] = json!({});
    traits["smithy.api#http"]["method"] = json!("GET");
    let settings = json!({"http":{"server":{"validation":{"extra_fields":"forbid"}}}});
    let ws = generate(&model, &settings, "fastapi/websocket_routes.ssp");
    assert!(ws.contains("auth_label=auth,"));
    assert!(ws.contains("auth: _AuthContext | None,"));
    assert!(ws.contains("ConfigDict(extra=\"forbid\")"));
    assert!(ws.contains("body: Required[Annotated[int, Field(strict=True)]]"));
    let protocol = generate(&model, &settings, "fastapi/route_group_protocol.ssp");
    assert!(protocol.contains("class InboxApiServiceProtocol(Protocol):\n    ..."));
    assert!(!protocol.contains("def receive("));
}

#[test]
fn signed_decimal_payload_uses_bounded_verification_and_exact_decoding() {
    let mut model = shapes();
    let body = &mut model["sample#Input"]["members"]["body"];
    body["target"] = json!("smithy.api#BigDecimal");
    body["traits"]["smithplates.codegen.http#signedBy"] = json!("auth");
    let settings = json!({"openTelemetry":{"enabled":true,"metrics":false}});
    let route = generate(&model, &settings, "fastapi/route_group_routes.ssp");
    assert!(route.contains("with _otel_server.authentication(request):"));
    assert!(route.contains("auth, _raw_body = await read_signed_body("));
    assert!(route.contains("decode_signed_json(_raw_body, decimal=True)"));
    assert!(route.contains("with _otel_server.handler(\"Api\", \"Receive\")"));
    let services = generate(&model, &settings, "app_services.ssp");
    assert!(services.contains("payload = await read_bounded_body(request)"));
    assert!(services.contains("parse_float=Decimal"));
}
