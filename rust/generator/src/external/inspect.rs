//! Read the same typed projections used by checked expressions.
use super::{Context, Data, Result, Term, Type, View, schema};
use serde_json::{Value, json};

pub fn inspect(v: &View<'_>) -> Result<Value> {
    let v = &Context {
        view: v,
        sql_names: &Default::default(),
    };
    let mut types = json!({});
    let mut values = json!({});
    let mut roots = vec![
        "id",
        "template",
        "role",
        "variant",
        "language",
        "package",
        "tag",
        "service",
        "operations",
        "models",
    ];
    if let Some(id) = v.subject {
        roots.extend([
            "subject",
            if v.shape(id)["type"] == "operation" {
                "operation"
            } else {
                "model"
            },
        ]);
    }
    if super::sql::available(v) {
        roots.push("sql_protocol");
    }
    for key in roots {
        let term = schema::root(schema::Bindings::new(v), key)?;
        types[key] = format!("{:?}", term.ty).into();
        values[key] = describe(v, term.ty, term.eval(v, &[])?)?;
    }
    Ok(json!({"types": types, "values": values}))
}

fn describe<'a>(v: &'a Context<'a>, ty: Type, value: Data<'a>) -> Result<Value> {
    use Type::*;
    match (ty, &value) {
        (Text, Data::Text(s)) => return Ok(json!(s.as_ref())),
        (Int, Data::Int(n)) => return Ok(json!(n)),
        (Bool, Data::Bool(b)) => return Ok(json!(b)),
        (Node, Data::Node(n)) => return Ok((**n).clone()),
        (Optional(_), Data::Optional(None)) => return Ok(Value::Null),
        (Optional(inner), Data::Optional(Some(item))) => {
            return describe(v, *inner, (**item).clone());
        }
        (List(inner), Data::List(items)) => {
            return items
                .iter()
                .map(|item| describe(v, *inner, item.clone()))
                .collect::<Result<Vec<_>>>()
                .map(Value::Array);
        }
        _ => {}
    }
    // Service operations and models are already present at the top level.
    let keys: &[&str] = match ty {
        Service => &[
            "id",
            "namespace",
            "name",
            "documentation",
            "version",
            "errors",
            "tags",
            "traits",
        ],
        Operation => &[
            "id",
            "namespace",
            "name",
            "documentation",
            "tags",
            "input",
            "output",
            "errors",
            "traits",
        ],
        Model => &[
            "id",
            "namespace",
            "name",
            "documentation",
            "kind",
            "ty",
            "fields",
            "tags",
            "traits",
        ],
        Field => &[
            "name",
            "smithy_name",
            "wire",
            "target",
            "ty",
            "optional",
            "documentation",
            "traits",
        ],
        Trait => &["id", "namespace", "name", "value"],
        Protocol => &[
            "operations",
            "results",
            "imports",
            "datetime",
            "decimal",
            "uuid",
            "uuid_module",
        ],
        Method => &["name", "response", "parameters"],
        Parameter => &["name", "ty"],
        ResultModel => &["name", "fields"],
        Import => &["module", "names", "grouped"],
        _ => return Err(format!("cannot inspect {ty:?}")),
    };
    let mut result = json!({});
    for key in keys {
        let parent = Term::new(ty, |_, locals| Ok(locals[0].clone()));
        let term = schema::property(parent, key)?;
        result[*key] = describe(v, term.ty, term.eval(v, std::slice::from_ref(&value))?)?;
    }
    Ok(result)
}
