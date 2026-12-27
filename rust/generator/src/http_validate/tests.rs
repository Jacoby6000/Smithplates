use super::*;
use serde_json::json;

const API: &str = "example#Api";
const OP: &str = "example#Send";
const INPUT: &str = "example#Request";
const OUTPUT: &str = "example#Response";
const AUTH: &str = "smithy.api#auth";
const BEARER: &str = "smithy.api#httpBearerAuth";
const KEY: &str = "smithy.api#httpApiKeyAuth";
const HTTP: &str = "smithy.api#http";

fn api() -> Value {
    model::normalize(&json!({"smithy":"2.0","shapes":{
        (API):{"type":"service","traits":{(model::HTTP):{}},"version":"1","operations":[{"target":OP}]},
        (OP):{"type":"operation","input":{"target":INPUT},"output":{"target":OUTPUT},
            "traits":{(HTTP):{"method":"POST","uri":"/send","code":200},"smithy.api#tags":["write"]}},
        (INPUT):{"type":"structure","members":{}},
        (OUTPUT):{"type":"structure","members":{}}
    }})).unwrap()
}

fn check(m: &Value, language: &str, settings: &Value) -> Result<Vec<String>, String> {
    let services = model::services(m, model::HTTP)?;
    let api = services.iter().find(|s| s.id == API).unwrap();
    validate(
        m,
        API,
        &api.operations,
        language,
        settings,
        std::path::Path::new("."),
    )
    .map(|(warnings, _)| warnings)
}

fn python(m: &Value) -> Result<Vec<String>, String> {
    check(
        m,
        "python",
        &json!({"http":{"server":{},"client":{"httpLibrary":"httpx2","mode":"both"}}}),
    )
}

fn reject(m: &Value, reason: &str) {
    let error = python(m).unwrap_err();
    assert!(error.contains(reason), "expected '{reason}' in '{error}'");
}

#[test]
fn service_and_message_contracts() {
    let mut m = api();
    m["shapes"][API]["version"] = json!("");
    reject(&m, "non-empty service version");
    m["shapes"][API]["version"] = json!("1");
    m["shapes"][API]["traits"][model::HTTP]["serialization"] = json!("xml");
    reject(&m, "Unsupported @httpService serialization 'xml'");
    m["shapes"][API]["traits"][model::HTTP] = json!({});
    m["shapes"][API]["operations"] = json!([]);
    reject(&m, "at least one HTTP-bound operation");
    let mut m = api();
    for side in ["input", "output"] {
        let old = m["shapes"][OP][side].take();
        m["shapes"][OP][side] = json!({"target":"smithy.api#String"});
        reject(
            &m,
            &format!("{side} shape 'smithy.api#String' must be a structure or Unit"),
        );
        m["shapes"][OP][side] = old;
    }
    m["shapes"][OP]["traits"][HTTP]["code"] = json!(600);
    reject(&m, "HTTP status code 600 is not a valid HTTP status");
}

#[test]
fn service_problems_warn_and_both_error_scopes_validate_codes() {
    for scope in [API, OP] {
        let mut m = api();
        m["shapes"][scope]["errors"] = json!([{"target":"example#Failure"}]);
        m["shapes"]["example#Failure"] = json!({"type":"structure","traits":{}});
        reject(&m, "must declare @error");
        m["shapes"]["example#Failure"]["traits"]["smithy.api#error"] = json!("client");
        reject(&m, "must declare @httpError or @httpProblem");
        m["shapes"]["example#Failure"]["traits"][PROBLEM] = json!({"title":"Missing","code":404});
        let warnings = python(&m).unwrap();
        if scope == API {
            assert_eq!(warnings.len(), 1);
            assert!(warnings[0].contains("about:blank") && warnings[0].contains("HTTPS URL"));
        } else {
            assert!(warnings.is_empty());
        }
        m["shapes"]["example#Failure"]["traits"]["smithy.api#httpError"] = json!(409);
        reject(&m, "different status codes");
        m["shapes"]["example#Failure"]["traits"][PROBLEM] =
            json!({"title":"Failure","type":"https://example.org/error"});
        assert!(python(&m).unwrap().is_empty());
        m["shapes"]["example#Failure"]["traits"]["smithy.api#httpError"] = json!(99);
        reject(&m, "HTTP status code 99");
    }
}

#[test]
fn path_members_are_required_and_order_warnings_exclude_body() {
    let mut m = api();
    m["shapes"][OP]["traits"][HTTP]["uri"] = json!("/a/{parent}/{key+}");
    m["shapes"][INPUT]["members"] = json!({
        "filter":{"target":"smithy.api#String","traits":{(QUERY):"f"}},
        "key":{"target":"smithy.api#String","traits":{(LABEL):{},(REQUIRED):{}}},
        "message":{"target":"smithy.api#String"},
        "parent":{"target":"smithy.api#String","traits":{(LABEL):{},(REQUIRED):{}}},
        "trace":{"target":"smithy.api#String","traits":{(HEADER):"X-Trace"}}
    });
    let warnings = python(&m).unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("[filter, key, parent, trace]"));
    assert!(warnings[0].ends_with("[trace, parent, key, filter]"));
    m["shapes"][INPUT]["members"]["key"]["traits"] = json!({(LABEL):{}});
    reject(&m, "must be required");
    m["shapes"][INPUT]["members"]["key"]["traits"] = json!({});
    reject(&m, "no matching @httpLabel");
    m["shapes"][OP]["traits"][HTTP]["uri"] = json!("/a");
    reject(&m, "does not match a URI label");
}

#[test]
fn resources_use_lifecycle_bindings_and_explicit_identifier_mappings() {
    let mut m = api();
    m["shapes"][API]["resources"] = json!([{"target":"example#Root"}]);
    m["shapes"]["example#Root"] =
        json!({"type":"resource","resources":[{"target":"example#Item"}]});
    m["shapes"]["example#Item"] = json!({"type":"resource","put":{"target":OP},"identifiers":{"itemId":{"target":"smithy.api#String"}}});
    m["shapes"][INPUT]["members"] = json!({"key":{"target":"smithy.api#String","traits":{"smithy.api#resourceIdentifier":"missing"}}});
    reject(
        &m,
        "identifier 'missing' but resource 'Item' declares identifiers: itemId",
    );
    m["shapes"][INPUT]["members"]["key"]["traits"] =
        json!({"smithy.api#resourceIdentifier":"itemId"});
    python(&m).unwrap();
    m["shapes"][INPUT]["traits"]["smithy.api#references"] = json!([{"resource":"example#Other"}]);
    reject(&m, "bound to unknown resource");
    m["shapes"][INPUT]["members"]["key"]["traits"] = json!({});
    m["shapes"][INPUT]["traits"]["smithy.api#references"] =
        json!([{"resource":"example#Item","ids":{"unknown":"key"}}]);
    reject(&m, "resource identifier 'unknown'");
}

#[test]
fn only_active_schemes_reserve_wire_names() {
    let mut m = api();
    m["shapes"][API]["traits"][BEARER] = json!({});
    m["shapes"][API]["traits"][KEY] =
        json!({"in":"header","name":"authorization","scheme":"bEaReR"});
    reject(
        &m,
        "authentication schemes collide on header 'authorization'",
    );
    m["shapes"][API]["traits"][KEY]["scheme"] = json!("Key");
    python(&m).unwrap();
    m["shapes"][API]["traits"][AUTH] = json!([BEARER]);
    m["shapes"][API]["traits"][KEY] = json!({"in":"query","name":"secret"});
    m["shapes"][INPUT]["members"] =
        json!({"data":{"target":"smithy.api#String","traits":{(HEADER):"aUTHorization"}}});
    reject(&m, "bound to header 'Authorization'");
    m["shapes"][OP]["traits"][AUTH] = json!([KEY]);
    python(&m).unwrap();
    m["shapes"][INPUT]["members"]["data"]["traits"] = json!({(QUERY):"Secret"});
    python(&m).unwrap();
    m["shapes"][INPUT]["members"]["data"]["traits"] = json!({(QUERY):"secret"});
    reject(&m, "bound to query parameter 'secret'");
    m["shapes"][OP]["traits"][AUTH] = json!([]);
    python(&m).unwrap();
}

#[test]
fn auth_catalog_rejects_unknown_unconfigured_and_unsupported_schemes() {
    let mut m = api();
    m["shapes"][OP]["traits"][AUTH] = json!([KEY]);
    reject(&m, "not configured on the service");
    m["shapes"][OP]["traits"][AUTH] = json!(["example#custom"]);
    reject(&m, "not a defined authentication scheme");
    m["shapes"]["example#custom"] =
        json!({"type":"structure","traits":{"smithy.api#authDefinition":{}}});
    m["shapes"][API]["traits"]["example#custom"] = json!({});
    reject(
        &m,
        "authentication scheme 'example#custom' is not supported",
    );
    let mut m = api();
    m["shapes"][API]["traits"][KEY] = json!({"name":"token","in":"query","scheme":"Key"});
    reject(&m, "scheme is only supported when in is 'header'");
    m["shapes"][API]["traits"][KEY] = json!({"name":"","in":"header"});
    reject(&m, "name must not be empty");
    let cookie = "smithplates.codegen.http#httpCookieAuth";
    let mut m = api();
    m["shapes"][API]["traits"][cookie] = json!({"name":"key=bad"});
    reject(&m, "valid HTTP cookie name");
    m["shapes"][API]["traits"][cookie] = json!({"name":"session"});
    m["shapes"][INPUT]["members"] =
        json!({"data":{"target":"smithy.api#String","traits":{(HEADER):"COOKIE"}}});
    reject(&m, "bound to header 'Cookie'");
}

#[test]
fn socket_messages_and_target_authentication() {
    let mut m = api();
    m["shapes"][OP]["traits"][SOCKET] = json!({});
    m["shapes"][OP]["output"]["target"] = json!(UNIT);
    m["shapes"][OP]["input"]["target"] = json!(UNIT);
    reject(&m, "@websocket operations must declare at least");
    m["shapes"][OP]["output"]["target"] = json!(OUTPUT);
    m["shapes"][OUTPUT] =
        json!({"type":"union","members":{"event":{"target":"smithy.api#String"}}});
    m["shapes"][API]["traits"][BEARER] = json!({});
    python(&m).unwrap();
    let fetch = json!({"http":{"client":{"httpLibrary":"fetch"}}});
    assert!(
        check(&m, "typescript", &fetch)
            .unwrap_err()
            .contains("authenticated WebSocket operation 'Send'")
    );
    m["shapes"][API]["traits"][KEY] = json!({"in":"header","name":"X-Key"});
    reject(&m, "authenticated WebSocket");
    m["shapes"][OP]["traits"][AUTH] = json!([]);
    check(&m, "typescript", &fetch).unwrap();
}

#[test]
fn target_checks_follow_tag_selection_but_ir_validation_is_unconditional() {
    let mut m = api();
    m["shapes"][API]["traits"][BEARER] = json!({});
    let mut settings =
        json!({"http":{"client":{"httpLibrary":"axios"},"outputs":[{"tags":["read"]}]}});
    check(&m, "typescript", &settings).unwrap();
    settings["http"]["outputs"][0]["tags"] = json!(["write"]);
    assert!(
        check(&m, "typescript", &settings)
            .unwrap_err()
            .contains("not supported by HTTP target 'axios'")
    );
    settings["http"]["client"]["httpLibrary"] = json!("fetch");
    check(&m, "typescript", &settings).unwrap();
    settings["http"]["client"]["templateDirectory"] = json!("classpath:custom");
    assert!(
        check(&m, "typescript", &settings)
            .unwrap_err()
            .contains("not supported by HTTP target 'fetch'")
    );
    settings["http"]["outputs"][0]["tags"] = json!(["missing"]);
    m["shapes"][OP]["traits"][AUTH] = json!([KEY]);
    assert!(
        check(&m, "typescript", &settings)
            .unwrap_err()
            .contains("not configured")
    );
}

fn signed() -> Value {
    let mut m = api();
    m["shapes"][INPUT]["members"] = json!({
        "proofValue":{"target":"smithy.api#String","traits":{(REQUIRED):{},(HEADER):"X-Proof"}},
        "data":{"target":"smithy.api#Blob","traits":{(REQUIRED):{},(PAYLOAD):{},(SIGNED):"proofValue"}}
    });
    m
}

#[test]
fn signatures_check_location_siblings_and_streaming() {
    python(&signed()).unwrap();
    for (path, replacement, reason) in [
        (
            "/example#Request/members/data/traits/smithplates.codegen.http#signedBy",
            json!("unknown"),
            "unknown signature",
        ),
        (
            "/example#Request/members/data/traits/smithplates.codegen.http#signedBy",
            json!("data"),
            "sign itself",
        ),
        (
            "/example#Request/members/data/traits",
            json!({(SIGNED):"proofValue"}),
            "required @httpPayload",
        ),
        (
            "/example#Request/members/proofValue/traits",
            json!({(HEADER):"Proof"}),
            "must be required",
        ),
        (
            "/example#Request/members/proofValue/traits",
            json!({(REQUIRED):{}}),
            "must use @httpHeader",
        ),
        (
            "/example#Request/members/proofValue/target",
            json!("smithy.api#Integer"),
            "must target a string",
        ),
        ("/example#Send/output/target", json!(INPUT), "not outputs"),
    ] {
        let mut m = signed();
        *m["shapes"].pointer_mut(path).unwrap() = replacement;
        let err = python(&m).unwrap_err();
        assert!(
            err.contains("@signedBy") && err.contains("$data") && err.contains(reason),
            "{err}"
        );
    }
    let mut m = signed();
    m["shapes"][INPUT]["members"]["extra"] = json!({"target":"smithy.api#Integer"});
    reject(&m, "only body member");
    let mut m = signed();
    m["shapes"]["smithy.api#Blob"]["traits"]["smithy.api#streaming"] = json!({});
    reject(&m, "streaming payloads cannot be signed");
    let mut m = signed();
    m["shapes"][OP]["traits"][SOCKET] = json!({});
    reject(&m, "not outputs or WebSockets");
}

#[test]
fn payload_reservations_and_trace_inheritance() {
    for header in ["cOnTeNt-tYpe", "Content-Length", "Transfer-Encoding"] {
        let mut m = signed();
        m["shapes"][API]["traits"][KEY] = json!({"in":"header","name":header});
        reject(&m, "transport-controlled");
        m["shapes"][OP]["traits"][AUTH] = json!([]);
        python(&m).unwrap();
        m["shapes"][INPUT]["members"]["data"]["traits"] = json!({(PAYLOAD):{}});
        m["shapes"][INPUT]["members"]["proofValue"]["traits"][HEADER] = json!(header);
        reject(&m, "transport-controlled");
    }
    let mut m = signed();
    m["shapes"][INPUT]["members"]["proofValue"]["traits"][HEADER] = json!("tracePARENT");
    let mut cfg = json!({"openTelemetry":{"enabled":true},"http":{"server":{},"client":{}}});
    assert!(
        check(&m, "python", &cfg)
            .unwrap_err()
            .contains("client tracing")
    );
    cfg["http"]["client"]["openTelemetry"] = json!({"traces":false});
    check(&m, "python", &cfg).unwrap();
    m["shapes"][OP]["traits"][HTTP]["uri"] = json!("/send?raw");
    reject(&m, "URI query literals");
}

#[test]
fn binary_and_signed_payloads_require_capable_targets() {
    let mut m = signed();
    let fetch = json!({"http":{"client":{"httpLibrary":"fetch"}}});
    assert!(
        check(&m, "typescript", &fetch)
            .unwrap_err()
            .contains("@signedBy")
    );
    m["shapes"][INPUT]["members"]["data"]["traits"] = json!({(PAYLOAD):{}});
    assert!(
        check(&m, "typescript", &fetch)
            .unwrap_err()
            .contains("blob HTTP payload")
    );
    m["shapes"][INPUT]["members"]["data"]["traits"] = json!({});
    check(&m, "typescript", &fetch).unwrap();
    m["shapes"][OUTPUT]["members"] = json!({
        "data":{"target":"smithy.api#Blob","traits":{(PAYLOAD):{}}},
        "trace":{"target":"smithy.api#String","traits":{(HEADER):"X-Trace"}}
    });
    reject(&m, "dynamic response headers");
}

#[test]
fn python_name_collisions_and_inherited_defaults() {
    let mut m = signed();
    let fields = m["shapes"][INPUT]["members"].as_object_mut().unwrap();
    let field = fields.remove("data").unwrap();
    fields.insert("proof_value".into(), field);
    reject(&m, "ambiguous Python parameter 'proof_value'");
    let mut m = signed();
    m["shapes"][INPUT]["members"]["data"]["target"] = json!("example#Instant");
    m["shapes"]["example#Instant"] = json!({"type":"timestamp","traits":{"smithy.api#default":0}});
    reject(&m, "Unsupported @default on @signedBy payload 'data'");
    m["shapes"][INPUT]["members"]["data"]["traits"]["smithy.api#default"] = Value::Null;
    python(&m).unwrap();
    let mut m = api();
    m["shapes"][API]["traits"][BEARER] = json!({});
    m["shapes"][API]["operations"] = json!([{"target":OP},{"target":"example#send"}]);
    m["shapes"]["example#send"] = m["shapes"][OP].clone();
    m["shapes"]["example#send"]["traits"][SOCKET] = json!({});
    python(&m).unwrap();
    m["shapes"]["example#send"]["traits"]["smithy.api#optionalAuth"] = json!({});
    reject(&m, "ambiguous Python auth binding 'send'");
}

#[test]
fn json_root_multipart_and_nested_timestamp_checks() {
    let mut m = signed();
    m["shapes"][INPUT]["members"]["data"]["traits"] = json!({
        (PAYLOAD):{},(REQUIRED):{},"smithplates.codegen.http#multipartFile":"proofValue"
    });
    python(&m).unwrap();
    m["shapes"][INPUT]["members"]["proofValue"]["target"] = json!("smithy.api#Integer");
    reject(&m, "required string route member");
    let mut m = api();
    m["shapes"][OUTPUT]["members"] = json!({
        "root":{"target":"smithy.api#String","traits":{"smithplates.codegen.http#jsonRoot":{}}},
        "extra":{"target":"smithy.api#Integer"}
    });
    reject(&m, "a JSON root must be the only response body member");
    m["shapes"][OUTPUT]["members"] = json!({"nested":{"target":"example#Nested"}});
    m["shapes"]["example#Nested"] = json!({"type":"structure","members":{
        "time":{"target":"example#Instant"},"next":{"target":"example#Nested"}
    }});
    m["shapes"]["example#Instant"] =
        json!({"type":"timestamp","traits":{"smithy.api#timestampFormat":"bad"}});
    reject(&m, "unsupported @timestampFormat");
    m["shapes"]["example#Nested"]["members"]["time"]["traits"]["smithy.api#timestampFormat"] =
        json!("http-date");
    python(&m).unwrap();
}

#[test]
fn input_and_response_payloads_keep_distinct_bindings() {
    for container in [INPUT, OUTPUT] {
        let mut m = api();
        m["shapes"][container]["members"] = json!({
            "body":{"target":"smithy.api#String","traits":{(PAYLOAD):{}}},
            "other":{"target":"smithy.api#String","traits":{(PAYLOAD):{}}}
        });
        reject(&m, "multiple @httpPayload members");
        m["shapes"][container]["members"]["other"]["traits"] = json!({});
        reject(&m, "must be the only");
        m["shapes"][container]["members"]["other"]["traits"] = json!({(HEADER):"X-Request"});
        python(&m).unwrap();
        m["shapes"][container]["members"]["body"]["traits"][HEADER] = json!("X-Content");
        reject(&m, "conflicting");
    }
    let mut m = api();
    m["shapes"][INPUT]["members"] = json!({
        "head":{"target":"smithy.api#String","traits":{(HEADER):"X-Mark"}},
        "other":{"target":"smithy.api#String","traits":{(HEADER):"x-mark"}}
    });
    reject(&m, "multiple input members bound to header");
}

#[test]
fn signatures_are_checked_across_all_http_services() {
    let mut m = signed();
    m["shapes"]["example#Other"] = json!({
        "type":"service","version":"1","traits":{(model::HTTP):{}},
        "operations":[{"target":"example#Share"}]
    });
    m["shapes"]["example#Share"] = m["shapes"][OP].clone();
    m["shapes"][OP]["input"]["target"] = json!(UNIT);
    python(&m).unwrap();
    m["shapes"][OP]["output"]["target"] = json!(INPUT);
    reject(&m, "not outputs or WebSockets");
    m["shapes"][OP]["output"]["target"] = json!(OUTPUT);
    m["shapes"]["example#Share"]["input"]["target"] = json!(UNIT);
    reject(&m, "only supported on HTTP input payloads");
}

#[test]
fn protected_services_require_original_http_pages_and_includes() {
    let tmp = tempfile::tempdir().unwrap();
    for group in ["fastapi", "httpx", "py_models", "py_bindings"] {
        let dest = tmp.path().join(group);
        std::fs::create_dir(&dest).unwrap();
        for entry in std::fs::read_dir(std::path::Path::new("templates").join(group)).unwrap() {
            let file = entry.unwrap();
            if file.path().is_file() {
                std::fs::copy(file.path(), dest.join(file.file_name())).unwrap();
            }
        }
    }
    let settings = json!({"python":{
        "enableExternalTemplates":true,"templateSourcesDirectory":".",
        "http":{"server":{},"client":{"httpLibrary":"httpx2","mode":"both"},
            "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}
    }});
    let generator = crate::Generator::new(&settings, tmp.path()).unwrap();
    let mut bearer = api();
    bearer["shapes"][API]["traits"][BEARER] = json!({});
    let mut socket = bearer.clone();
    socket["shapes"][OP]["traits"][SOCKET] = json!({});
    socket["shapes"][OP]["input"]["target"] = json!(UNIT);
    socket["shapes"][OUTPUT] =
        json!({"type":"union","members":{"event":{"target":"smithy.api#String"}}});
    for (model, file) in [
        (&bearer, "py_bindings/operation_bindings.py"),
        (&bearer, "py_models/model_validation.py"),
        (&socket, "httpx/websocket_client.txt"),
        (&signed(), "fastapi/operation.py"),
    ] {
        generator.generate(model).unwrap();
        let path = tmp.path().join(file);
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, "# replaced").unwrap();
        let err = generator.generate(model).unwrap_err().message;
        assert!(
            err.contains(file) && err.contains("unmodified bundled HTTP"),
            "{err}"
        );
        std::fs::write(path, original).unwrap();
    }
}

#[test]
fn authentication_and_signatures_reject_only_enabled_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let deck = json!({"shared":[{"id":"extra","artifactKind":"src","binding":{"type":"service"},"outputPath":"extra","template":"extra.txt"}],
        "variants":{"httpx.sync":[{"id":"replace","artifactKind":"src","binding":{"type":"service"},"outputPath":"registry.py",
            "template":"replacement.txt","overrides":"python.http.client.httpx.sync_client_registry"}]}});
    std::fs::write(dir.path().join("outputs.json"), deck.to_string()).unwrap();
    let mut settings = json!({"enableExternalTemplates":true,"http":{
        "client":{"additionalTemplatesDirectory":dir.path()},"outputs":[{"targets":["models"]}]
    }});
    let mut m = api();
    m["shapes"][API]["traits"][BEARER] = json!({});
    check(&m, "python", &settings).unwrap();
    check(&signed(), "python", &settings).unwrap();
    settings["http"]["client"]["mode"] = json!("both");
    assert!(
        check(&m, "python", &settings)
            .unwrap_err()
            .contains("authenticated REST operation")
    );
    assert!(
        check(&signed(), "python", &settings)
            .unwrap_err()
            .contains("without overrides")
    );
    m["shapes"][OP]["traits"][AUTH] = json!([]);
    check(&m, "python", &settings).unwrap();
}
