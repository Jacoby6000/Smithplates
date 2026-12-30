use super::*;
use crate::{Strategy, model};
use serde_json::json;
use std::path::Path;

fn generate(shapes: &Value, settings: &Value, template: &str) -> Result<String, String> {
    with_view(shapes, settings, template, |view| {
        crate::external::compare_pages(view, |v, programs| {
            render(v, &mut Cache::new(v.model), programs)
        })
    })
}

fn with_view<T>(
    shapes: &Value,
    settings: &Value,
    template: &str,
    check: impl FnOnce(View<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let model = model::normalize(&json!({"smithy":"2.0", "shapes": shapes}))?;
    let operations: Vec<_> = shapes
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, shape)| shape["type"] == "operation")
        .map(|(id, _)| id.clone())
        .collect();
    let view = View {
        model: &model,
        language: "python",
        settings,
        output: &Value::Null,
        service: "example#Api",
        operations: &operations,
        models: &[],
        subject: None,
        tag: Some("file-items"),
        role: "client",
        variant: "httpx",
        template,
        id: "",
        package: "my.sdk",
        strategy: &Strategy::new("python")?,
        root: Path::new("."),
    };
    check(view)
}

fn shapes() -> Value {
    json!({
        "example#Api": {"type":"service", "traits":{"smithplates.codegen.http#httpService":{}}},
        "example#Submit": {
            "type":"operation", "input":{"target":"example#Input"}, "output":{"target":"example#Result"},
            "traits":{"smithy.api#http":{"uri":"/items/{itemId}","method":"POST","code":201},
                "smithy.api#tags":["file-items"]}
        },
        "example#Input": {"type":"structure", "members":{
            "itemId":{"target":"smithy.api#String","traits":{"smithy.api#httpLabel":{},"smithy.api#required":{}}},
            "payload":{"target":"other#Entry","traits":{"smithy.api#httpPayload":{},"smithy.api#required":{}}}
        }},
        "other#Entry":{"type":"structure","members":{"next":{"target":"other#Entry"}}},
        "example#Result":{"type":"structure"}
    })
}

#[test]
fn registry_and_routes_share_bindings_but_keep_route_parameter_names_local() -> Result<(), String> {
    let mut shapes = shapes();
    shapes["example#Input"]["members"]["quote"] = json!({
        "target":"smithy.api#String","traits":{"smithy.api#httpQuery":"q"}
    });
    shapes["other#Entry"]["members"]["value"] = json!({
        "target":"smithy.api#String","traits":{"smithplates.codegen.http#explicitNull":{}}
    });
    shapes["example#Read"] = json!({"type":"operation","traits":{
        "smithy.api#tags":["other"],"smithy.api#http":{"uri":"/read","method":"GET"}
    }});
    let settings = json!({"http":{"client":{"httpLibrary":"httpx2","mode":"both"}}});
    with_view(&shapes, &settings, "client_registry.ssp", |v| {
        let mut cache = Cache::new(v.model);
        let mut programs = Programs::default();
        render(&v, &mut cache, &mut programs)?;
        let submit = Rc::clone(&cache.select(&v, false)?[0]);
        let group = View {
            operations: &["example#Submit".into()],
            ..v
        };
        assert!(Rc::ptr_eq(&submit, &cache.select(&group, false)?[0]));
        for (template, client) in [
            ("httpx/route_group_client.ssp", "httpx2.AsyncClient"),
            ("httpx/sync_route_group_client.ssp", "httpx2.Client"),
        ] {
            let page = render(&View { template, ..group }, &mut cache, &mut programs)?;
            assert!(page.contains(client));
            assert!(page.contains("quote_: str | None"));
            assert!(page.contains("exclude=_body_exclusions(payload)"));
            assert!(!page.contains("def read("));
        }
        assert!(submit.members.iter().any(|m| m.param == "quote"));
        let response = View {
            template: "client_response.ssp",
            ..v
        };
        let page = render(&response, &mut cache, &mut programs)?;
        assert!(page.contains("def body_exclusions("));
        assert!(page.contains("read_binding"));
        Ok(())
    })
}

#[test]
fn shared_operation_uses_each_services_auth_and_errors() -> Result<(), String> {
    let mut shapes = shapes();
    shapes["example#Private"] = json!({
        "type":"service","traits":{"smithy.api#httpBearerAuth":{}},
        "errors":[{"target":"example#Denied"}]
    });
    shapes["example#Denied"] = json!({"type":"structure","traits":{
        "smithy.api#error":"client","smithy.api#httpError":403
    }});
    with_view(&shapes, &json!({}), "httpx/route_group_client.ssp", |v| {
        let mut cache = Cache::new(v.model);
        for (service, private) in [("example#Api", false), ("example#Private", true)] {
            let page = render(&View { service, ..v }, &mut cache, &mut Programs::default())?;
            assert_eq!(page.contains("apply_operation_auth("), private);
            assert_eq!(page.contains("Result | Denied"), private);
        }
        Ok(())
    })
}

#[test]
fn narrower_page_defers_errors_until_first_use_in_view_order() -> Result<(), String> {
    let mut shapes = shapes();
    for id in ["example#Z", "example#A"] {
        shapes[id] = json!({"type":"operation"});
    }
    with_view(&shapes, &json!({}), "__init__.ssp", |v| {
        let mut cache = Cache::new(v.model);
        let mut programs = Programs::default();
        let group = View {
            operations: &["example#Submit".into()],
            ..v
        };
        render(&group, &mut cache, &mut programs)?;
        assert_eq!(
            render(&v, &mut cache, &mut programs).unwrap_err(),
            "example#Z: missing @http URI"
        );
        Ok(())
    })
}

#[test]
fn model_and_runtime_imports_are_independent_of_service_package() {
    let shapes = shapes();
    let mut settings = json!({"http":{"rootNamespace":"app.v1","client":{"httpLibrary":"httpx2"}},
                              "openTelemetry":{"enabled":true}});
    let route = generate(&shapes, &settings, "httpx/sync_route_group_client.ssp").unwrap();
    assert!(route.contains("from app.v1.example.result import Result"));
    assert!(route.contains("from app.v1.other.entry import Entry"));
    assert!(route.contains("from my.sdk.api.client import client_response as _responses"));
    assert!(route.contains("return _responses.submit_binding.parse(response, _observation)"));
    assert!(!route.contains("cast("));
    assert!(route.contains("client: httpx2.Client"));
    settings["http"]["modelsPackageName"] = json!("shared.types");
    settings["http"]["client"]["openTelemetry"] = json!({"traces":false});
    let response = generate(&shapes, &settings, "client_response.ssp").unwrap();
    assert!(response.contains("from shared.types.result import Result"));
    assert!(response.contains(r#"submit_binding = _bind("submit", _v_Result)"#));
    assert_eq!(response.matches("Result.model_validate").count(), 1);
    assert!(response.contains("from app.v1.smithplates.codegen import _otel_http"));
    assert!(response.contains("with nullcontext():"));
    assert!(!response.contains("_otel.inject"));
    settings["http"]["client"]["openTelemetry"]["metrics"] = json!(false);
    assert!(
        !generate(&shapes, &settings, "client_response.ssp")
            .unwrap()
            .contains("_otel_http")
    );
}

#[test]
fn response_models_can_share_names_with_binding_helpers() {
    let mut shapes = shapes();
    shapes["example#Submit"]["output"]["target"] = json!("example#ResponseBinding");
    shapes["example#ResponseBinding"] = json!({"type":"structure"});
    shapes["example#Submit"]["errors"] = json!([
        {"target":"example#ClientResponseError"},
        {"target":"example#ClientOperationHttpBinding"}
    ]);
    for (id, status) in [
        ("example#ClientResponseError", 400),
        ("example#ClientOperationHttpBinding", 409),
    ] {
        shapes[id] = json!({"type":"structure", "traits":{"smithy.api#error":"client", "smithy.api#httpError":status}});
    }
    let response = generate(&shapes, &json!({}), "client_response.ssp").unwrap();
    assert!(response.contains("class ClientResponseError(Exception):"));
    assert!(response.contains("import ClientResponseError as ClientResponseError_"));
    assert!(response.contains("import ResponseBinding as ResponseBinding_"));
    assert!(response.contains("operation: _ClientOperationHttpBinding"));
    assert!(response.contains("submit_binding: ResponseBinding[ResponseBinding_ | ClientResponseError_ | ClientOperationHttpBinding]"));
    assert!(response.contains(r#""ClientResponseError": ClientResponseError_.model_validate"#));
}

#[test]
fn distinct_contracts_share_only_ordered_error_sets() {
    let mut shapes = shapes();
    shapes["example#Api"]["errors"] =
        json!([{"target":"example#Missing"},{"target":"example#Busy"}]);
    for (id, kind, status) in [
        ("example#Missing", "client", 404),
        ("example#Busy", "server", 503),
    ] {
        shapes[id] = json!({"type":"structure","traits":{"smithy.api#error":kind,"smithy.api#httpError":status}});
    }
    shapes["example#Upload"] = shapes["example#Submit"].clone();
    let render = |shapes: &Value| generate(shapes, &json!({}), "client_response.ssp").unwrap();
    let aliases = render(&shapes);
    assert!(aliases.contains("upload_binding = submit_binding"));
    assert!(!aliases.contains("_Errors0"));

    shapes["example#Create"] = shapes["example#Submit"].clone();
    shapes["example#Create"]["output"]["target"] = json!("example#_Errors0");
    shapes["example#_Errors0"] = json!({"type":"structure"});
    shapes["example#Create"]["traits"]["smithplates.codegen.http#emptySuccess"] = json!({});
    shapes["example#Read"] = shapes["example#Submit"].clone();
    shapes["example#Read"]["errors"] = json!([{"target":"example#Busy"}]);
    let response = render(&shapes);
    assert!(response.contains("_Errors0_ = (\n    Missing\n    | Busy\n)"));
    assert!(response.contains("_errors0: dict[str, Callable[[object], _Errors0_]]"));
    assert!(response.contains("create_binding: ResponseBinding[_Errors0 | _Errors0_ | None]"));
    assert!(response.contains("{**_v__Errors0, **_errors0, **_empty}"));
    assert!(response.contains("submit_binding: ResponseBinding[Result | _Errors0_]"));
    assert!(response.contains("{**_v_Result, **_errors0}"));
    assert!(response.contains("read_binding: ResponseBinding[Result | Busy | Missing]"));
    assert!(response.contains("{**_v_Result, **_v_Busy, **_v_Missing}"));
    assert!(response.contains("upload_binding = submit_binding"));
}

#[test]
fn framework_locals_preserve_trailing_underscores_and_avoid_reserved_names() {
    let fw = Framework {
        reserved: ["_encoded_item", "_encoded_item__", "Mapping", "_Mapping"]
            .map(String::from)
            .into(),
    };
    assert_eq!(fw.local("_encoded_item"), "__encoded_item");
    assert_eq!(fw.local("_encoded_item__"), "__encoded_item__");
    assert_eq!(fw.binding("Mapping"), "Mapping as _Mapping_");
}

#[test]
fn external_response_models_and_validators_share_import_order() {
    let mut shapes = shapes();
    shapes["example#Submit"]["output"]["target"] = json!("example#__path__");
    shapes["example#__path__"] = json!({"type":"structure"});
    shapes["example#Read"] = shapes["example#Submit"].clone();
    shapes["example#Read"]["output"]["target"] = json!("example.details#Result");
    shapes["example.details#Result"] = json!({"type":"structure"});

    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("httpx")).unwrap();
    std::fs::write(
        root.path().join("httpx/client_response.txt"),
        "{% for m in models %}{{ m.class_name }}\n{% endfor %}\
         {% for v in validators %}{{ v.source.class_name }}\n{% endfor %}",
    )
    .unwrap();
    let settings = json!({"enableExternalTemplates":true,"templateSourcesDirectory":root.path()});
    let page = with_view(&shapes, &settings, "client_response.ssp", |view| {
        render(&view, &mut Cache::new(view.model), &mut Programs::default())
    })
    .unwrap();
    assert_eq!(page, "Result\n__path__\nResult\n__path__\n");
}

#[test]
fn aliases_share_decoder_fields_with_external_pages() -> Result<(), String> {
    use crate::external::record::{Access, Data};

    let mut shapes = shapes();
    shapes["example#Api"]["errors"] = json!([{"target":"example#Missing"}]);
    shapes["example#Missing"] = json!({"type":"structure","traits":{
        "smithy.api#error":"client","smithy.api#httpError":404
    }});
    shapes["example#Upload"] = shapes["example#Submit"].clone();
    shapes["example#Upload"]["traits"]["smithy.api#http"]["uri"] = json!("/upload/{itemId}");
    with_view(&shapes, &json!({}), "client_response.ssp", |v| {
        let common = Common::new(&v)?;
        let mut fw = Framework::default();
        let validators = ["example#Result", "example#Missing"]
            .map(|id| (id, Validator::new(&v, &common, &mut fw, id)))
            .into();
        let mut cache = Cache::new(v.model);
        let ops = cache.select(&v, common.auth)?;
        let (bindings, groups) =
            response_bindings(&v, ops.iter().map(Rc::as_ref), &validators, &fw)?;
        assert!(groups.is_empty());
        let alias = &bindings[1];
        assert_eq!(alias.alias, Some("submit"));
        assert!(Rc::ptr_eq(&bindings[0].decoder, &alias.decoder));
        assert_eq!(alias.field("annotation").as_str(), "Result | Missing");
        assert_eq!(
            alias.field("mapping").as_str(),
            "{**_v_Result, **_v_Missing}"
        );
        assert!(matches!(alias.field("validators"), Data::List(values) if values.len() == 2));
        Ok(())
    })
}

#[test]
fn unit_bindings_distinguish_an_extra_204() {
    let mut shapes = shapes();
    shapes["example#Submit"]["output"] = json!({"target":"smithy.api#Unit"});
    shapes["example#Upload"] = shapes["example#Submit"].clone();
    shapes["example#Upload"]["traits"]["smithplates.codegen.http#emptySuccess"] = json!({});
    let response = generate(&shapes, &json!({}), "client_response.ssp").unwrap();
    assert!(response.contains(r#"submit_binding = _bind("submit", _empty)"#));
    assert!(response.contains(r#"upload_binding = _bind("upload", _empty)"#));
}

#[test]
fn typed_blob_aliases_require_matching_static_headers() {
    let mut shapes = shapes();
    shapes["example#Result"] = json!({"type":"structure", "members":{
        "body":{"target":"smithy.api#Blob", "traits":{"smithy.api#httpPayload":{}}}
    }});
    for op in ["Upload", "UploadWithHeader"] {
        let id = format!("example#{op}");
        shapes[&id] = shapes["example#Submit"].clone();
        shapes[&id]["traits"]["smithy.api#http"]["uri"] = json!(format!("/{op}"));
    }
    shapes["example#Tagged"] = shapes["example#Result"].clone();
    shapes["example#Tagged"]["traits"] = json!({
        "smithplates.codegen.http#httpStaticHeader":{"name":"X-Version","value":"2"}
    });
    shapes["example#UploadWithHeader"]["output"]["target"] = json!("example#Tagged");
    let response = generate(&shapes, &json!({}), "client_response.ssp").unwrap();
    assert!(response.contains("upload_binding = submit_binding"));
    assert!(response.contains("upload_with_header_binding: ResponseBinding[bytes] = _bind("));
    assert_eq!(response.matches("blob=(201, lambda data: data)").count(), 2);
}

#[test]
fn recursive_input_preserves_explicit_null_and_response_root_alias() {
    let mut shapes = shapes();
    shapes["other#Entry"]["members"]["value"] = json!({
        "target":"smithy.api#String","traits":{"smithplates.codegen.http#explicitNull":{}}
    });
    shapes["example#Submit"]["traits"]["smithplates.codegen.http#omitUnset"] = json!({});
    shapes["example#Submit"]["traits"]["smithplates.codegen.http#emptySuccess"] = json!({});
    shapes["example#Submit"]["output"]["target"] = json!("example#id");
    shapes["example#id"] = json!({"type":"structure","members":{
        "items":{"target":"other#Entry","traits":{"smithplates.codegen.http#jsonRoot":{},"smithy.api#jsonName":"item-list"}},
        "etag":{"target":"smithy.api#String","traits":{"smithy.api#httpHeader":"ETag"}}
    }});
    let route = generate(&shapes, &json!({}), "httpx/route_group_client.ssp").unwrap();
    assert!(route.contains("exclude=_body_exclusions(payload), exclude_unset=True"));
    assert!(route.contains(") -> id_ | None:"));
    let response = generate(&shapes, &json!({}), "client_response.ssp").unwrap();
    assert!(response.contains(r#""id": "item-list""#));
    assert!(response.contains(r#""id": id_.model_validate"#));
    shapes["example#id"]["members"]["extra"] = json!({"target":"smithy.api#Integer"});
    assert!(
        generate(&shapes, &json!({}), "client_response.ssp")
            .unwrap_err()
            .contains("only response body member")
    );
}

#[test]
fn blob_request_query_uses_timestamp_element_format_for_type_and_values() {
    let mut shapes = shapes();
    shapes["example#Input"]["members"]["payload"]["target"] = json!("smithy.api#Blob");
    shapes["example#Input"]["members"]["times"] = json!({
        "target":"example#Times","traits":{"smithy.api#httpQuery":"at"}
    });
    shapes["example#Time"] =
        json!({"type":"timestamp","traits":{"smithy.api#timestampFormat":"http-date"}});
    shapes["example#Times"] = json!({"type":"list","member":{
        "target":"example#Time","traits":{"smithy.api#timestampFormat":"epoch-seconds"}
    }});
    let route = generate(&shapes, &json!({}), "httpx/route_group_client.ssp").unwrap();
    assert!(route.contains("times: list[float] | None"));
    assert!(route.contains(
        r#"_serialize_query_value(value, timestamp_format="epoch-seconds") for value in times"#
    ));
}

#[test]
fn multipart_filename_uses_renamed_required_route_parameter() {
    let mut shapes = shapes();
    shapes["example#Input"]["members"]["payload"] = json!({
        "target":"smithy.api#Blob","traits":{"smithy.api#httpPayload":{},"smithy.api#required":{},
            "smithy.api#jsonName":"the-file","smithplates.codegen.http#multipartFile":"itemId"}
    });
    let settings = json!({"http":{"client":{"openTelemetry":{"enabled":true,"metrics":false}}}});
    let route = generate(&shapes, &settings, "httpx/route_group_client.ssp").unwrap();
    assert!(
        route.contains(r#"files={"the-file": (item_id, payload, "application/octet-stream")}"#)
    );
    assert!(route.contains("_prepare_request(_observation, request, multipart=True)"));
    let response = generate(&shapes, &settings, "client_response.ssp").unwrap();
    assert!(response.contains("metrics=False"));
    assert!(response.contains("_otel.inject(request.headers)"));
    shapes["example#Input"]["members"]["itemId"]["target"] = json!("smithy.api#Integer");
    assert!(
        generate(&shapes, &settings, "httpx/route_group_client.ssp")
            .unwrap_err()
            .contains("required string route member")
    );
}
