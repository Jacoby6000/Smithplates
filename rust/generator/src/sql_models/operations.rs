use super::shapes::{
    DERIVED, ModelUse, PRIMARY, TABLE, UNIT, annotation, columns, generated, has, input_type,
    managed_timestamp, members, model, parameter, target,
};
use super::{Field, Model, SqlView};
use crate::{
    View, name,
    sql_ir::{Cardinality, Join},
};
use serde_json::Value;

pub(super) struct Operation {
    pub name: String,
    pub parameters: Vec<Field>,
    pub response: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Query {
    Insert,
    SelectOne,
    Update,
    Delete,
}

fn query(op: &Value) -> Option<(Query, &Value)> {
    [
        (Query::Insert, "smithplates.codegen.sql#sqlDeriveInsert"),
        (
            Query::SelectOne,
            "smithplates.codegen.sql#sqlDeriveSelectOne",
        ),
        (Query::Update, "smithplates.codegen.sql#sqlDeriveUpdate"),
        (Query::Delete, "smithplates.codegen.sql#sqlDeriveDelete"),
    ]
    .into_iter()
    .find_map(|(kind, key)| {
        let spec = &op["traits"][key];
        (!spec.is_null()).then_some((kind, spec))
    })
}

pub(super) fn ordered<'a>(v: &'a View<'_>) -> Vec<&'a str> {
    let mut ids: Vec<_> = v.operations.iter().map(String::as_str).collect();
    // Smithy's JSON serializer sorts operation IDs. Preserve explicit ordering
    // when available; otherwise group derived methods in CRUD order.
    if ids.is_sorted() {
        let declared: Vec<_> = v.shape(v.service)["operations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|op| op["target"].as_str())
            .filter(|id| ids.binary_search(id).is_ok())
            .collect();
        if declared.len() == ids.len() && !declared.is_sorted() {
            return declared;
        }
        if ids.iter().all(|id| query(v.shape(id)).is_some()) {
            ids.sort_by_cached_key(|id| query(v.shape(id)).map(|(kind, _)| kind));
        }
    }
    ids
}

pub(super) fn derive(
    v: &SqlView<'_>,
    id: &str,
    joins: &[Join],
    projections: &super::Projections<'_>,
) -> Result<(Operation, Option<Model>), String> {
    let op = v.shape(id);
    let input = op["input"]["target"].as_str().unwrap_or(UNIT);
    let output = op["output"]["target"].as_str().unwrap_or(UNIT);
    if has(op, "smithplates.codegen.sql#sqlDeriveSelect") && input == DERIVED {
        return Err(format!(
            "{id}: @sqlDeriveSelect cannot expand {DERIVED} in a SQL protocol"
        ));
    }
    let mut result = None;
    let mut insert_key = None;
    let query = query(op);
    let parameters = if let Some((kind, spec)) = query {
        if input != DERIVED {
            return Err(format!("{id} input must be {DERIVED}"));
        }
        let table_id = table_ref(v, id, &spec["targetTable"])?;
        match kind {
            Query::Insert => insert_key = validate_insert(v, id, table_id, output)?,
            Query::Update | Query::Delete => {
                let out = v.shape(output);
                let mut fields = members(out);
                let boolean_wrapper = out["type"] == "structure"
                    && matches!((fields.next(), fields.next()), (Some((_, m)), None) if m["target"] == "smithy.api#Boolean");
                if output != "smithy.api#Boolean" && !boolean_wrapper {
                    return Err(format!("{id}: expected Boolean or a single Boolean member"));
                }
            }
            Query::SelectOne => {
                let expected = if joins.is_empty() { table_id } else { DERIVED };
                if output != expected {
                    return Err(format!("{id}: expected output {expected}, got {output}"));
                }
                if !joins.is_empty() {
                    result = Some(joined_result(v, id, table_id, joins)?);
                }
            }
        }
        parameters(v, id, table_id, kind)?
    } else if input == UNIT {
        Vec::new()
    } else if input == DERIVED || v.shape(input)["type"] != "structure" {
        return Err(format!("{id}: expected structure input, got {input}"));
    } else {
        columns(v.shape(input))
            .into_iter()
            .map(|(key, member)| {
                Ok(Field {
                    name: key.to_owned(),
                    ty: input_type(v, v.shape(input), key, member, projections.get(input))?,
                })
            })
            .collect::<Result<_, String>>()?
    };

    let mut responses = Vec::new();
    if let Some(model) = &result {
        responses.push(model.name.clone());
    } else if let Some(key) = insert_key {
        responses.push(key);
    } else if output != UNIT {
        responses.push(annotation(v, output, &Value::Null, false, &|_| false)?);
    }
    if matches!(query, Some((Query::SelectOne, _))) {
        responses.push("None".to_owned());
    } else {
        for error in op["errors"].as_array().into_iter().flatten() {
            responses.push(name(target(error)?).to_owned());
        }
    }
    let response = if responses.is_empty() {
        "None".to_owned()
    } else {
        responses.join(" | ")
    };
    Ok((
        Operation {
            name: v.strategy.function(name(id)),
            parameters,
            response,
        },
        result,
    ))
}

fn validate_insert(
    v: &SqlView<'_>,
    op: &str,
    table_id: &str,
    output: &str,
) -> Result<Option<String>, String> {
    let table = v.shape(table_id);
    if matches!(output, UNIT | DERIVED) {
        return Err(format!(
            "{op}: derived inserts must return a key or a structure"
        ));
    }
    if v.shape(output)["type"] == "structure" {
        for (key, _) in members(v.shape(output)) {
            if table["members"].get(key).is_none() {
                return Err(format!("{op}: {key} is not a member of {table_id}"));
            }
        }
    } else if let Some((key, member)) =
        members(table).find(|(_, m)| has(m, PRIMARY) && m["target"] == output)
    {
        return Ok(Some(parameter(v, key, member)?.ty));
    } else {
        return Err(format!(
            "{op}: {output} does not match a primary key on {table_id}"
        ));
    }
    Ok(None)
}

fn parameters(v: &SqlView<'_>, op: &str, table: &str, kind: Query) -> Result<Vec<Field>, String> {
    let mut params = Vec::new();
    let mut keys = Vec::new();
    for (key, member) in columns(v.shape(table)) {
        if kind == Query::Insert {
            if !generated(member) {
                params.push(parameter(v, key, member)?);
            }
        } else if has(member, PRIMARY) {
            keys.push(parameter(v, key, member)?);
        } else if kind == Query::Update && !managed_timestamp(member) {
            params.push(parameter(v, key, member)?);
        }
    }
    if kind != Query::Insert && keys.is_empty() {
        return Err(format!("{op}: {table} has no primary key"));
    }
    if kind == Query::Update && params.is_empty() {
        return Err(format!("{op}: {table} has no updatable columns"));
    }
    // UPDATE binds all SET columns before the primary key predicates.
    params.extend(keys);
    Ok(params)
}

fn table_ref<'a>(v: &View<'_>, op: &str, reference: &'a Value) -> Result<&'a str, String> {
    let id = reference
        .as_str()
        .ok_or_else(|| format!("{op}: missing table reference"))?;
    if !has(v.shape(id), TABLE) {
        return Err(format!("{op}: {id} is not a SQL table"));
    }
    Ok(id)
}

fn joined_result(
    v: &SqlView<'_>,
    op: &str,
    primary: &str,
    joins: &[Join],
) -> Result<Model, String> {
    let mut result = model(v, primary, ModelUse::Row, None)?;
    result.name = format!("{}Result", name(op));
    for join in joins {
        let (name, ty) = joined_field(v, join)?;
        result.fields.push(Field { name, ty });
    }
    Ok(result)
}

pub(crate) fn joined_field(v: &View<'_>, join: &Join) -> Result<(String, String), String> {
    let model = name(&join.table.id);
    let key = v.strategy.member(model);
    Ok(
        match join.nested.ok_or("missing joined result cardinality")? {
            Cardinality::Many => (plural(&key), format!("list[{model}]")),
            Cardinality::Optional => (key, format!("{model} | None")),
            Cardinality::One => (key, model.to_string()),
        },
    )
}

fn plural(word: &str) -> String {
    if word.ends_with('s') {
        format!("{word}es")
    } else if let Some(stem) = word.strip_suffix('y')
        && !stem.is_empty()
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        format!("{stem}ies")
    } else {
        format!("{word}s")
    }
}
