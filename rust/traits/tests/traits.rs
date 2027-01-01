use serde_json::json;
use smithplates_traits::{MODELS, VERSION, validate_trait};
use std::{collections::BTreeMap, fs, path::Path};

#[test]
fn sdk_embeds_every_trait_file_verbatim() {
    let mut expected = BTreeMap::new();
    for entry in fs::read_dir("models").unwrap() {
        let entry = entry.unwrap();
        assert!(entry.file_type().unwrap().is_file());
        let name = entry.file_name().into_string().unwrap();
        let idl = fs::read_to_string(entry.path()).unwrap();
        assert!(expected.insert(name, idl).is_none());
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
fn manual_migration_requires_table_ids_and_one_action_per_supplied_dialect() {
    let id = "smithplates.codegen.sql#sqlManualMigration";
    let valid = json!({"version":2,"tables":["app#Foo"],"sqlite":{"up":"DROP TABLE foo;"}});
    validate_trait(id, &valid).unwrap();
    for (key, value) in [
        ("version", json!(1)),
        ("version", json!(2.5)),
        ("tables", json!([])),
        ("tables", json!(["Foo"])),
        ("tables", json!(["app..db#Item"])),
        ("tables", json!(["app#Item.old"])),
        ("tables", json!(["app#1Item"])),
        ("tables", json!(["app#Foo", "app#Foo"])),
        ("sqlite", json!({})),
        ("sqlite", json!({"up":"  "})),
        ("postgres", json!({"performed":false})),
        ("postgres", json!({"up":"SQL","performed":"done"})),
        ("other", json!(null)),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = value;
        assert!(validate_trait(id, &invalid).is_err(), "{invalid}");
    }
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

#[test]
fn aggregate_imports_match_feature_trait_crate_slices_and_version() {
    let http = smithplates_http_traits::MODELS;
    let sql = smithplates_sql_traits::MODELS;
    assert_eq!(http.len(), 3);
    assert_eq!(sql.len(), 2);
    assert_eq!(MODELS.len(), http.len() + sql.len());
    assert_eq!(&MODELS[..http.len()], http);
    assert_eq!(&MODELS[http.len()..], sql);
    assert_eq!(
        MODELS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        [
            "smithplates.codegen.http.smithy",
            "smithplates.codegen.http.model-policies.smithy",
            "smithplates.codegen.http.client-bindings.smithy",
            "smithplates.codegen.sql.smithy",
            "smithplates.codegen.sql.service.smithy",
        ]
    );
    assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    assert_eq!(VERSION, smithplates_http_traits::VERSION);
    assert_eq!(VERSION, smithplates_sql_traits::VERSION);
}

#[test]
fn aggregate_validation_matches_http_and_sql_feature_checks() {
    let cases = [
        (
            "smithplates.codegen.http#httpStaticHeader",
            json!({"name": "X-Test", "value": ""}),
        ),
        (
            "smithplates.codegen.http#httpStaticHeader",
            json!({"name": "", "value": "test"}),
        ),
        (
            "smithplates.codegen.http#httpProblem",
            json!({"title": "Missing"}),
        ),
        ("smithplates.codegen.http#httpProblem", json!({"title": ""})),
        (
            "smithplates.codegen.sql#sqlManualMigration",
            json!({"version": 2, "tables": ["app#Foo"], "sqlite": {"up": "DROP TABLE foo;"}}),
        ),
        (
            "smithplates.codegen.sql#sqlManualMigration",
            json!({"version": 1, "tables": [], "other": null}),
        ),
        (
            "smithplates.codegen.sql#sqlDeriveSelect",
            json!({"from": {"table": "example#Item"}, "projections": "*"}),
        ),
        (
            "smithplates.codegen.sql#sqlDeriveSelect",
            json!({"projections": [{"alias": "n", "source": "*", "aggregate": "bad"}]}),
        ),
        ("example#unrelated", json!({"anything": true})),
    ];
    for (id, value) in cases {
        let expected = smithplates_http_traits::validate_trait(id, &value)
            .and_then(|()| smithplates_sql_traits::validate_trait(id, &value));
        assert_eq!(validate_trait(id, &value), expected, "{id}: {value}");
    }
    for (id, value, fragment) in [
        (
            "smithplates.codegen.http#httpStaticHeader",
            json!({"name": "", "value": "test"}),
            "httpStaticHeader.name",
        ),
        (
            "smithplates.codegen.http#httpProblem",
            json!({"title": ""}),
            "httpProblem.title",
        ),
        (
            "smithplates.codegen.sql#sqlManualMigration",
            json!({"version": 1, "tables": ["app#Foo"], "sqlite": {"up": "DROP TABLE foo;"}}),
            "sqlManualMigration.version",
        ),
        (
            "smithplates.codegen.sql#sqlDeriveSelect",
            json!({"projections": [{"alias": "n", "source": "*", "aggregate": "bad"}]}),
            "sqlDeriveSelect.projections[0].aggregate",
        ),
    ] {
        let expected = smithplates_http_traits::validate_trait(id, &value)
            .and_then(|()| smithplates_sql_traits::validate_trait(id, &value))
            .unwrap_err();
        let actual = validate_trait(id, &value).unwrap_err();
        assert_eq!(actual, expected, "{id}: {value}");
        assert!(actual.contains(fragment), "{actual}");
    }
}
