use super::*;
use crate::model;
use serde_json::json;

const SERVICE: &str = "example#Repository";
const OP: &str = "example#Query";
const ITEM: &str = "example#Item";
const CATEGORY: &str = "example#Category";
const INPUT: &str = "example#Input";
const STRING: &str = "smithy.api#String";
const FK: &str = "smithplates.codegen.sql#sqlForeignKey";

fn base() -> Value {
    json!({"smithy":"2.0","shapes":{
        (ITEM): {"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}},
            "members":{
                "id":{"target":STRING,"traits":{"smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlAutoUuid":{}}},
                "category":{"target":STRING,"traits":{(FK):{"references":CATEGORY},"smithplates.codegen.sql#sqlColumn":{"name":"category_id"}}},
                "name":{"target":STRING}
            }},
        (CATEGORY): {"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"categories"}},
            "members":{
                "id":{"target":STRING,"traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}},
                "name":{"target":STRING}
            }},
        (INPUT): {"type":"structure","members":{"minCount":{"target":"smithy.api#Integer"},"id":{"target":STRING}}},
        (SERVICE): {"type":"service","version":"1","operations":[{"target":OP}],"traits":{"smithplates.codegen.sql#sqlService":{}}},
        (OP): {"type":"operation","input":{"target":INPUT},"output":{"target":DERIVED}}
    }})
}

fn check(model: &Value) -> Result<Schema, String> {
    let model = model::normalize(model)?;
    let services = model::services(&model, model::SQL)?;
    extract(&model, &services)
}

fn query(kind: &str, input: &str, output: &str, spec: Value) -> Value {
    let mut m = base();
    let op = &mut m["shapes"][OP];
    op["input"]["target"] = input.into();
    op["output"]["target"] = output.into();
    op["traits"] = json!({(format!("smithplates.codegen.sql#sqlDerive{kind}")):spec});
    m
}

fn select(spec: Value) -> Result<Select, String> {
    let schema = check(&query("Select", INPUT, DERIVED, spec))?;
    let Some(Query::Select(select)) = schema.queries.into_values().next() else {
        panic!("missing select")
    };
    Ok(select)
}

fn from() -> Value {
    json!({"from":{"table":ITEM,"alias":"i"},"joins":[{"table":CATEGORY,"tableAlias":"c"}]})
}

#[test]
fn star_expands_in_table_order_and_keeps_physical_names() {
    let select = select(from()).unwrap();
    let aliases: Vec<_> = select
        .projections
        .iter()
        .map(|p| p.alias.as_str())
        .collect();
    assert_eq!(aliases, ["i_id", "i_category", "i_name", "c_id", "c_name"]);
    let column = QualifiedColumn {
        alias: "i".into(),
        column: "category_id".into(),
    };
    assert_eq!(
        select.projections[1].expression,
        Expression::Column(column.clone())
    );
    assert_eq!(select.joins[0].on.as_ref().unwrap().0, column);
}

#[test]
fn grouped_aggregate_having_and_pagination() {
    let mut spec = from();
    spec["projections"] = json!([
        {"alias":"cat","source":"category"},
        {"alias":"n","source":"*","aggregate":"count"}
    ]);
    spec["groupBy"] = json!(["i.category_id"]);
    spec["where"] = json!([{"left":"i.id","right":"input.id"}]);
    spec["having"] = json!([{"left":"n","right":"input.minCount"}]);
    spec["orderBy"] = json!([{"projection":"n","direction":"desc"}]);
    spec["limitInputMember"] = "minCount".into();
    let result = select(spec.clone()).unwrap();
    assert_eq!(result.projections[1].expression, Expression::CountAll);
    assert_eq!(
        result.having,
        [Predicate::Equal(
            Operand::Projection("n".into()),
            Operand::Input("minCount".into())
        )]
    );
    assert_eq!(result.order_by[0].direction, Direction::Desc);
    assert_eq!(result.limit_input.as_deref(), Some("minCount"));
    assert_eq!(
        Query::Select(result).bound_members().collect::<Vec<_>>(),
        ["id", "minCount", "minCount"]
    );
    spec["where"] = spec["having"].clone();
    assert!(select(spec).unwrap_err().contains("where"));
}

#[test]
fn invalid_select_references_and_contracts() {
    for (key, value, error) in [
        ("groupBy", json!(["i.id"]), "cannot be used"),
        ("projections", json!([]), "at least one"),
        (
            "projections",
            json!([{"alias":"n","source":"*","aggregate":"sum"}]),
            "does not match",
        ),
        (
            "projections",
            json!([{"alias":"n","source":"i.id","aggregate":"median"}]),
            "projections[0].aggregate",
        ),
        (
            "projections",
            json!([{"alias":"n","source":"i.id"},{"alias":"n","source":"c.id"}]),
            "duplicate result alias",
        ),
        (
            "projections",
            json!([{"alias":"item","source":"id"}]),
            "ambiguous",
        ),
        (
            "projections",
            json!([{"alias":"item","source":"z.id"}]),
            "unknown table alias",
        ),
        (
            "projections",
            json!([{"alias":"item","source":"i.other"}]),
            "does not match",
        ),
        (
            "where",
            json!([{"left":"i.id","right":"input.missing"}]),
            "input member 'missing'",
        ),
        (
            "where",
            json!([{"left":"i.id","right":"input.id","operator":"!="}]),
            "unsupported operator",
        ),
        (
            "joins",
            json!([{"table":CATEGORY,"tableAlias":"i"}]),
            "duplicate table alias",
        ),
        ("joins", json!([{"table":ITEM}]), "duplicates primary"),
        ("joins", json!([{"table":INPUT}]), "invalid @sqlTable"),
        (
            "joins",
            json!([{"table":CATEGORY,"type":"other"}]),
            "unsupported join type",
        ),
        ("offsetInputMember", json!("unknown"), "offsetInputMember"),
    ] {
        let mut spec = from();
        spec[key] = value;
        let reason = select(spec).unwrap_err();
        assert!(reason.contains(error), "{reason}");
    }
    for (key, value, error) in [
        ("groupBy", json!(["i.name"]), "missing projection"),
        ("groupBy", json!(["i.other"]), "invalid column"),
        (
            "orderBy",
            json!([{"projection":"other"}]),
            "unknown projection",
        ),
        (
            "orderBy",
            json!([{"projection":"item","direction":"other"}]),
            "unsupported direction",
        ),
    ] {
        let mut spec = from();
        spec["projections"] = json!([{"alias":"item","source":"i.id"}]);
        spec[key] = value;
        assert!(select(spec).unwrap_err().contains(error));
    }
    for (input, output) in [
        (UNIT, DERIVED),
        (DERIVED, DERIVED),
        (STRING, DERIVED),
        (INPUT, STRING),
    ] {
        assert!(check(&query("Select", input, output, from())).is_err());
    }
}

#[test]
fn validate_all_queries_even_without_a_service_or_dialect() {
    let target = json!({"targetTable":ITEM});
    for (kind, input, output, error) in [
        ("Insert", UNIT, STRING, "input must be"),
        ("Insert", INPUT, STRING, "input must be"),
        ("Insert", DERIVED, UNIT, "primary key target"),
        ("Insert", DERIVED, BOOLEAN, "does not match"),
        ("Insert", DERIVED, INPUT, "minCount"),
        ("Update", INPUT, BOOLEAN, "input must be"),
        ("Update", DERIVED, STRING, "Boolean"),
        ("Delete", INPUT, BOOLEAN, "input must be"),
        ("Delete", DERIVED, STRING, "Boolean"),
        ("SelectOne", INPUT, ITEM, "input must be"),
        ("SelectOne", DERIVED, DERIVED, "target @sqlTable"),
    ] {
        let mut m = query(kind, input, output, target.clone());
        m["shapes"].as_object_mut().unwrap().remove(SERVICE);
        let reason = check(&m).unwrap_err();
        assert!(reason.contains(error), "{reason}");
    }
    let mut m = query("Update", DERIVED, BOOLEAN, target);
    m["shapes"][ITEM]["members"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| key == "id");
    assert!(check(&m).unwrap_err().contains("no updatable columns"));
}

#[test]
fn missing_primary_keys_fail_before_delete_and_select_one() {
    for (kind, output) in [("Delete", BOOLEAN), ("SelectOne", ITEM)] {
        let mut m = query(kind, DERIVED, output, json!({"targetTable":ITEM}));
        m["shapes"][ITEM]["members"]["id"]["traits"] = json!({});
        let error = check(&m).unwrap_err();
        assert!(
            error.contains(ITEM) && error.contains("no @sqlPrimaryKey"),
            "{error}"
        );
    }
}

#[test]
fn composite_keys_distinguish_scalar_return_order_from_binding_order() {
    let mut m = query("Insert", DERIVED, STRING, json!({"targetTable":ITEM}));
    let fields = &mut m["shapes"][ITEM]["members"];
    fields["id"]["traits"] = json!({
        "smithplates.codegen.sql#sqlPrimaryKey":{},
        "smithplates.codegen.sql#sqlColumnIndex":{"index":1}
    });
    fields["name"]["traits"] = json!({"smithplates.codegen.sql#sqlPrimaryKey":{}});
    let schema = check(&m).unwrap();
    let Query::Insert {
        columns, returning, ..
    } = &schema.queries[OP]
    else {
        panic!()
    };
    assert_eq!(columns, &["category", "name", "id"]);
    assert_eq!(returning, &["id"]);
    m["shapes"][OP]["traits"] =
        json!({"smithplates.codegen.sql#sqlDeriveUpdate":{"targetTable":ITEM}});
    m["shapes"][OP]["output"]["target"] = INPUT.into();
    m["shapes"][INPUT]["members"] = json!({"changed":{"target":BOOLEAN}});
    let schema = check(&m).unwrap();
    let update = &schema.queries[OP];
    assert_eq!(
        update.bound_members().collect::<Vec<_>>(),
        ["category", "name", "id"]
    );
    assert!(
        matches!(update, Query::Update { boolean_member: Some(name), .. } if name == "changed")
    );
    m["shapes"][INPUT]["members"]["extra"] = json!({"target":BOOLEAN});
    assert!(
        check(&m)
            .unwrap_err()
            .contains("exactly one Boolean member")
    );
}

#[test]
fn managed_columns_and_required_key_in_structure_update() {
    let mut m = base();
    let shapes = &mut m["shapes"];
    shapes[ITEM]["members"]["changed"] = json!({"target":"smithy.api#Timestamp","traits":{"smithplates.codegen.sql#sqlUpdatedTimestamp":{}}});
    shapes[INPUT]["traits"] = json!({"smithplates.codegen.sql#sqlUpdate":{"tableRef":ITEM}});
    shapes[INPUT]["members"] = json!({"changed":{"target":"smithy.api#Timestamp"}});
    let error = check(&m).unwrap_err();
    assert!(error.contains("missing required") && error.contains("database-managed"));
    m["shapes"][INPUT]["members"] = json!({"id":{"target":STRING},"name":{"target":STRING}});
    let schema = check(&m).unwrap();
    let Query::Update {
        set,
        keys,
        returning,
        ..
    } = &schema.queries[INPUT]
    else {
        panic!()
    };
    assert_eq!(set, &["name"]);
    assert_eq!(keys, &["id"]);
    assert_eq!(returning, &["changed"]);
}

#[test]
fn nullable_edge_breaks_required_insert_cycle() {
    let mut m = query("Insert", DERIVED, STRING, json!({"targetTable":ITEM}));
    m["shapes"][CATEGORY]["members"]["item"] =
        json!({"target":STRING,"traits":{(FK):{"references":ITEM},"smithy.api#required":{}}});
    let schema = check(&m).unwrap();
    let Query::Insert {
        columns, returning, ..
    } = &schema.queries[OP]
    else {
        panic!()
    };
    assert_eq!(columns, &["category", "name"]);
    assert_eq!(returning, &["id"]);
    m["shapes"][ITEM]["members"]["category"]["traits"]["smithy.api#required"] = json!({});
    assert!(
        check(&m)
            .unwrap_err()
            .contains("required foreign-key cycle")
    );
}

#[test]
fn collection_joins_and_ambiguous_relationships() {
    let spec = json!({"targetTable":CATEGORY,"joins":[{"table":ITEM}]});
    assert!(check(&query("SelectOne", DERIVED, CATEGORY, spec.clone())).is_err());
    let mut m = query("SelectOne", DERIVED, DERIVED, spec);
    let schema = check(&m).unwrap();
    let Query::SelectOne { joins, .. } = &schema.queries[OP] else {
        panic!()
    };
    assert_eq!(joins[0].kind, JoinKind::Left);
    assert_eq!(joins[0].nested, Some(Cardinality::Many));
    m["shapes"][ITEM]["members"]["other"] =
        json!({"target":STRING,"traits":{(FK):{"references":CATEGORY}}});
    assert!(check(&m).unwrap_err().contains("multiple @sqlForeignKey"));
}

#[test]
fn transitive_joins_follow_the_nearest_related_alias() {
    const OWNER: &str = "example#Owner";
    let spec = json!({"targetTable":ITEM,"joins":[
        {"table":CATEGORY,"tableAlias":"c"},{"table":OWNER,"tableAlias":"o"}
    ]});
    let mut m = query("SelectOne", DERIVED, DERIVED, spec);
    let shapes = &mut m["shapes"];
    shapes[OWNER] = json!({"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"owners"}},
        "members":{"id":{"target":STRING,"traits":{"smithplates.codegen.sql#sqlPrimaryKey":{}}}}});
    shapes[CATEGORY]["members"]["owner"] = json!({"target":STRING,"traits":{
        (FK):{"references":OWNER},"smithy.api#required":{}
    }});
    shapes[ITEM]["members"]["owner"] =
        json!({"target":STRING,"traits":{(FK):{"references":OWNER}}});
    let schema = check(&m).unwrap();
    let Query::SelectOne { joins, .. } = &schema.queries[OP] else {
        panic!()
    };
    assert_eq!(joins[0].nested, Some(Cardinality::Optional));
    assert_eq!(joins[1].nested, Some(Cardinality::One));
    let (left, right) = joins[1].on.as_ref().unwrap();
    assert_eq!(left.alias, "c");
    assert_eq!(right.alias, "o");
}

#[test]
fn only_cross_joins_allow_unrelated_tables_in_a_select() {
    let mut m = query("Select", INPUT, DERIVED, from());
    m["shapes"][ITEM]["members"]["category"]["traits"] = json!({});
    assert!(check(&m).unwrap_err().contains("no @sqlForeignKey"));
    m["shapes"][OP]["traits"]["smithplates.codegen.sql#sqlDeriveSelect"]["joins"][0]["type"] =
        "cross".into();
    let schema = check(&m).unwrap();
    let Query::Select(select) = &schema.queries[OP] else {
        panic!()
    };
    assert_eq!(select.joins[0].kind, JoinKind::Cross);
    assert!(select.joins[0].on.is_none());
}

#[test]
fn service_contracts_and_plain_operations() {
    let mut m = base();
    m["shapes"][OP] = json!({"type":"operation"});
    assert_eq!(
        check(&m).unwrap().services[SERVICE].operations[0].input,
        UNIT
    );
    m["shapes"][OP]["errors"] = json!([{"target":STRING}]);
    assert!(check(&m).unwrap_err().contains("must be a structure"));
    m["shapes"][SERVICE]["operations"] = json!([]);
    assert!(check(&m).unwrap_err().contains("at least one operation"));
    m["shapes"][SERVICE]["version"] = "".into();
    m["shapes"][SERVICE]["resources"] = json!([{"target":"example#Resource"}]);
    m["shapes"]["example#Resource"] = json!({"type":"resource"});
    let reason = check(&m).unwrap_err();
    assert!(
        reason.contains("non-empty service version")
            && reason.contains("resources are not supported")
    );
}
