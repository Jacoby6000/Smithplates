use serde_json::json;
use smithplates_traits::{MODELS, validate_trait};
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn sdk_embeds_every_manifest_entry_verbatim() {
    let mut expected = BTreeMap::new();
    for module in fs::read_dir("../../modules").unwrap() {
        let root = module
            .unwrap()
            .path()
            .join("src/main/resources/META-INF/smithy");
        let manifest = root.join("manifest");
        if manifest.exists() {
            for name in fs::read_to_string(manifest).unwrap().lines() {
                let idl = fs::read_to_string(root.join(name)).unwrap();
                assert!(expected.insert(name.to_owned(), idl).is_none());
            }
        }
    }
    assert_eq!(MODELS.len(), expected.len());
    for &(name, idl) in MODELS {
        assert_eq!(Path::new(name).extension().unwrap(), "smithy");
        assert_eq!(expected.remove(name).as_deref(), Some(idl), "{name}");
    }
}

#[test]
fn provider_checks_distinguish_empty_names_from_empty_values() {
    let header = "smithplates.codegen.http#httpStaticHeader";
    let problem = "smithplates.codegen.http#httpProblem";
    validate_trait(header, &json!({"name":"X-Test", "value":""})).unwrap();
    validate_trait(problem, &json!({"title":"Missing"})).unwrap();
    assert!(validate_trait(header, &json!({"name":"", "value":"test"})).is_err());
    assert!(validate_trait(problem, &json!({"title":""})).is_err());
}

#[test]
fn projection_document_accepts_star_or_typed_entries() {
    let select = "smithplates.codegen.sql#sqlDeriveSelect";
    let mut node = json!({"from":{"table":"example#Item"}});
    validate_trait(select, &node).unwrap();
    for valid in [
        json!("*"),
        json!([{"alias":"id","source":"id"},{"alias":"n","source":"*","aggregate":"COUNT"}]),
    ] {
        node["projections"] = valid;
        validate_trait(select, &node).unwrap();
    }
    for (invalid, path) in [
        (json!("id"), "projections"),
        (json!(null), "projections"),
        (json!({"alias":"id"}), "projections"),
        (json!([{"source":"id"}]), "projections[0].alias"),
        (json!([{"alias":"id","source":1}]), "projections[0].source"),
        (
            json!([{"alias":"n","source":"*","aggregate":"bad"}]),
            "projections[0].aggregate",
        ),
    ] {
        node["projections"] = invalid;
        let error = validate_trait(select, &node).unwrap_err();
        assert!(error.contains(&format!("{select}.{path}")), "{error}");
    }
}
