use serde_json::{Value, json};
use smithplates::{Generator, model};

const UNIT: &str = "smithy.api#Unit";
const SOCKET: &str = "smithplates.codegen.http#websocket";
const SIGNED: &str = "smithplates.codegen.http#signedBy";
const PAYLOAD: &str = "smithy.api#httpPayload";
const HEADER: &str = "smithy.api#httpHeader";
const REQUIRED: &str = "smithy.api#required";

const API: &str = "example#Api";
const OP: &str = "example#Send";
const INPUT: &str = "example#Request";
const OUTPUT: &str = "example#Response";
const BEARER: &str = "smithy.api#httpBearerAuth";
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

fn signed() -> Value {
    let mut m = api();
    m["shapes"][INPUT]["members"] = json!({
        "proofValue":{"target":"smithy.api#String","traits":{(REQUIRED):{},(HEADER):"X-Proof"}},
        "data":{"target":"smithy.api#Blob","traits":{(REQUIRED):{},(PAYLOAD):{},(SIGNED):"proofValue"}}
    });
    m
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
    let generator = Generator::new(&settings, tmp.path()).unwrap();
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
