use super::*;
use crate::model::{Service, normalize};
use serde_json::{Value, json};

fn projection(shapes: Value) -> Value {
    normalize(&json!({"smithy": "2.0", "shapes": shapes})).unwrap()
}

fn selection() -> Service {
    Service {
        id: "a#Api".into(),
        operations: vec!["a#Read".into()],
    }
}

fn reference(id: &str) -> NeutralType {
    NeutralType::ModelRef(id.parse().unwrap())
}

#[test]
fn selected_models_imports_and_resolution_are_distinct() {
    let model = projection(json!({
        "a#Api": {"type": "service", "errors": [{"target": "b#Error"}]},
        "a#Read": {"type": "operation", "input": {"target": "a#Data"},
            "output": {"target": "a#Data"}, "errors": [{"target": "b#Error"}]},
        "a#Data": {"type": "structure", "members": {
            "index": {"target": "a#Index"},
            "again": {"target": "a#Key"},
            "next": {"target": "a#Data"}
        }},
        "a#Index": {"type": "map", "key": {"target": "a#Key"}, "value": {"target": "a#Items"}},
        "a#Items": {"type": "list", "member": {"target": "a#Item"}, "traits": {"smithy.api#sparse": {}}},
        "a#Item": {"type": "structure", "members": {"code": {"target": "a#Code"}}},
        "a#Code": {"type": "long"},
        "a#Key": {"type": "string"},
        "b#Error": {"type": "structure"},
        "a#Unrelated": {"type": "string"}
    }));
    let ids = crate::model::reachable(&model, &[selection()], false).unwrap();
    let system = lower(&model, &[selection()], &ids).unwrap();
    assert_eq!(
        system
            .selected_models()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["a#Data", "a#Item", "b#Error"]
    );
    assert!(system.resolve("a#Unrelated").is_none());
    assert!(system.resolve("a#Index").is_none());
    assert_eq!(
        system.underlying(&reference("a#Code")).unwrap(),
        &NeutralType::Long
    );
    let data = system.resolve("a#Data").unwrap();
    assert_eq!(
        data.used_types()
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["a#Key", "a#Item", "a#Data"]
    );
    let ModelKind::Structure(fields) = &data.kind else {
        panic!()
    };
    assert_eq!(
        fields[0].ty,
        NeutralType::Map(
            Box::new(reference("a#Key")),
            Box::new(NeutralType::List(Box::new(reference("a#Item").optional()))),
        )
        .optional()
    );
    assert_eq!(
        system.services[0]
            .used_types()
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["a#Data", "b#Error"]
    );
}

#[test]
fn inherited_traits_keep_exact_values_and_local_precedence() {
    let node: Value = serde_json::from_str(r#"{"z":null,"a":[true,"value",{"n":123456789012345678901234567890.123456789012345678901}],"i":9999999999999999999999999999999999999999999}"#).unwrap();
    let model = projection(json!({
        "a#Api": {"type": "service", "traits": {"x#note": node, "smithy.api#documentation": "API"}},
        "a#Read": {"type": "operation", "input": {"target": "a#Data"},
            "traits": {"x#note": node, "smithy.api#tags": ["second", "first"]}},
        "a#Base": {"type": "structure", "traits": {
            "smithy.api#mixin": {"localTraits": ["x#private"]}, "x#private": {}, "x#note": node
        }, "members": {"field": {"target": "smithy.api#String", "traits": {"x#note": node, "x#flag": false}}}},
        "a#Data": {"type": "structure", "mixins": [{"target": "a#Base"}],
            "members": {"field": {"target": "smithy.api#String", "traits": {"x#flag": true}}}}
    }));
    let system = lower(&model, &[selection()], &["a#Data".into()]).unwrap();
    let service = &system.services[0];
    assert_eq!(service.meta.documentation.as_deref(), Some("API"));
    assert_eq!(service.operations[0].meta.tags, ["second", "first"]);
    let data = system.resolve("a#Data").unwrap();
    assert_eq!(data.meta.traits.len(), 1);
    let ModelKind::Structure(fields) = &data.kind else {
        panic!()
    };
    assert_eq!(
        fields[0].traits["x#flag"].value,
        SmithyNodeValue::Boolean(true)
    );
    let note = &fields[0].traits["x#note"];
    assert!(!note.synthetic);
    for traits in [
        &service.meta.traits,
        &service.operations[0].meta.traits,
        &data.meta.traits,
    ] {
        assert_eq!(&traits["x#note"], note);
    }
    use SmithyNodeValue as Node;
    let Node::Object(obj) = &note.value else {
        panic!()
    };
    assert_eq!(
        obj.keys().map(String::as_str).collect::<Vec<_>>(),
        ["a", "i", "z"]
    );
    assert_eq!(obj["z"], Node::Null);
    assert_eq!(
        obj["i"],
        Node::Number("9999999999999999999999999999999999999999999".into())
    );
    let Node::Array(items) = &obj["a"] else {
        panic!()
    };
    assert_eq!(items[0], Node::Boolean(true));
    assert_eq!(items[1], Node::String("value".into()));
    let Node::Object(nested) = &items[2] else {
        panic!()
    };
    assert_eq!(
        nested["n"],
        Node::Number("123456789012345678901234567890.123456789012345678901".into())
    );
}

#[test]
fn neutral_kinds_and_member_overrides() {
    use NeutralType as T;
    let model = projection(json!({
        "a#When": {"type":"timestamp","traits":{"smithy.api#timestampFormat":"epoch-seconds"}},
        "a#Data": {"type":"structure","members":{
            "at": {"target":"a#When","traits":{"smithy.api#timestampFormat":"date-time","smithy.api#required":{}}},
            "until": {"target":"a#When"},
            "size": {"target":"smithy.api#Integer","traits":{"smithy.api#required":{},"smithy.api#default":5}}
        }},
        "a#Choice": {"type":"union","members":{"mode":{"target":"a#Mode","traits":{"x#marker":{}}}}},
        "a#Mode": {"type":"enum","members":{"On":{"target":"smithy.api#Unit","traits":{"x#marker":{}}}}},
        "a#Priority": {"type":"intEnum","members":{"Low":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":-2}}}}
    }));
    let system = lower(
        &model,
        &[],
        &["a#Data".into(), "a#Choice".into(), "a#Priority".into()],
    )
    .unwrap();
    let ModelKind::Structure(fields) = &system.models["a#Data"].kind else {
        panic!()
    };
    assert_eq!(fields[0].ty, T::Timestamp(TimestampFormat::DateTime));
    assert_eq!(
        fields[1].ty,
        T::Timestamp(TimestampFormat::EpochSeconds).optional()
    );
    assert_eq!(fields[2].ty, T::Integer.optional().optional());
    let ModelKind::Union(members) = &system.models["a#Choice"].kind else {
        panic!()
    };
    assert_eq!(members[0].ty, reference("a#Mode"));
    assert!(members[0].traits.contains_key("x#marker"));
    let ModelKind::Enum { base, values } = &system.models["a#Mode"].kind else {
        panic!()
    };
    assert_eq!(base, &T::String);
    assert!(values[0].traits["smithy.api#enumValue"].synthetic);
    assert!(values[0].traits.contains_key("x#marker"));
    let ModelKind::Enum { base, values } = &system.models["a#Priority"].kind else {
        panic!()
    };
    assert_eq!(base, &T::Integer);
    assert_eq!(values[0].value, PrimitiveLiteral::Integer(-2));
    for (id, ty) in [
        ("String", T::String),
        ("Byte", T::Integer),
        ("Short", T::Integer),
        ("Integer", T::Integer),
        ("Long", T::Long),
        ("Boolean", T::Boolean),
        ("Float", T::Float),
        ("Double", T::Double),
        ("BigDecimal", T::BigDecimal),
        ("BigInteger", T::BigInteger),
        ("Document", T::Document),
        ("Blob", T::Bytes),
    ] {
        assert_eq!(
            resolve_type(&model, &format!("smithy.api#{id}")).unwrap(),
            ty
        );
    }
}

#[test]
fn typed_feature_metadata_and_transitive_aliases() {
    let model = projection(json!({
        "a#Root":{"type":"string"},"a#Next":{"type":"string"},"a#End":{"type":"integer"},
        "a#Api":{"type":"service"},"a#Read":{"type":"operation","output":{"target":"a#Root"}}
    }));
    let system: System<bool, usize, String> = lower_with(
        &model,
        &[selection()],
        &["a#Next".into(), "a#End".into()],
        |system, _| {
            for (from, to) in [("a#Root", "a#Next"), ("a#Next", "a#End")] {
                let m = system.models.get_mut(from).unwrap();
                m.kind = ModelKind::Alias(reference(to));
                m.meta.feature = true;
            }
            system.services[0].meta.feature = 1;
            system.services[0].operations[0].meta.feature = "read".into();
        },
    )
    .unwrap();
    assert!(system.models["a#Root"].meta.feature);
    assert_eq!(system.services[0].meta.feature, 1);
    assert_eq!(system.services[0].operations[0].meta.feature, "read");
    assert_eq!(
        system.underlying(&reference("a#Root")).unwrap(),
        &NeutralType::Integer
    );
    let nested = reference("a#Root").optional();
    assert_eq!(system.underlying(&nested).unwrap(), &nested);
}

#[test]
fn structural_and_feature_diagnostics_accumulate_in_stable_order() {
    let model = projection(json!({
        "a#Api":{"type":"service"},
        "a#Read":{"type":"operation","input":{"target":"a#Missing"},"errors":[{"target":"a#Error"}]},
        "a#X":{"type":"string"}, "a#Y":{"type":"string"},
        "a#Cycle":{"type":"list","member":{"target":"a#Cycle"}}
    }));
    let mut service = selection();
    service.operations.push("a#Read".into());
    let check = |ids: &[String]| {
        lower_with::<(), (), ()>(
            &model,
            std::slice::from_ref(&service),
            ids,
            |system, errors| {
                system.models.get_mut("a#X").unwrap().kind = ModelKind::Alias(reference("a#Y"));
                system.models.get_mut("a#Y").unwrap().kind = ModelKind::Alias(reference("a#X"));
                errors.push("feature rejected a#Read".into());
            },
        )
        .unwrap_err()
    };
    let mut ids = ["a#X", "a#Y", "a#Cycle", "a#X", "a#Api"].map(str::to_owned);
    let errors = check(&ids);
    ids.reverse();
    assert_eq!(check(&ids), errors);
    for diagnostic in [
        "cyclic alias: a#X -> a#Y -> a#X",
        "cyclic alias: a#Cycle -> a#Cycle",
        "duplicate model ID: a#X",
        "duplicate model and service ID: a#Api",
        "duplicate operation ID: a#Read",
        "input of operation a#Read: unresolved model reference: a#Missing",
        "errors of operation a#Read: unresolved model reference: a#Error",
        "feature rejected a#Read",
    ] {
        assert_eq!(errors.matches(diagnostic).count(), 1, "{errors}");
    }
}
