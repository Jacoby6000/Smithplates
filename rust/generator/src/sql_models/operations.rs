use super::shapes::{
    DERIVED, ModelUse, UNIT, annotation, columns, has, input_type, model, parameter, target,
};
use super::{Field, Model, SqlView};
use crate::{
    View, name,
    sql_ir::{Cardinality, Join, Query},
};
use serde_json::Value;

pub(super) struct Operation {
    pub name: String,
    pub parameters: Vec<Field>,
    pub response: String,
}

fn crud_order(op: &Value) -> Option<usize> {
    [
        "smithplates.codegen.sql#sqlDeriveInsert",
        "smithplates.codegen.sql#sqlDeriveSelectOne",
        "smithplates.codegen.sql#sqlDeriveUpdate",
        "smithplates.codegen.sql#sqlDeriveDelete",
    ]
    .into_iter()
    .position(|key| has(op, key))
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
        if ids.iter().all(|id| crud_order(v.shape(id)).is_some()) {
            ids.sort_by_cached_key(|id| crud_order(v.shape(id)));
        }
    }
    ids
}

pub(super) fn derive(
    v: &SqlView<'_>,
    id: &str,
    query: Option<&Query>,
    projections: &super::Projections<'_>,
) -> Result<(Operation, Option<Model>), String> {
    let op = v.shape(id);
    let input = op["input"]["target"].as_str().unwrap_or(UNIT);
    let output = op["output"]["target"].as_str().unwrap_or(UNIT);
    if matches!(query, Some(Query::Select(_))) && input == DERIVED {
        return Err(format!(
            "{id}: @sqlDeriveSelect cannot expand {DERIVED} in a SQL protocol"
        ));
    }
    let result = match query {
        Some(Query::SelectOne { from, joins, .. }) if !joins.is_empty() => {
            Some(joined_result(v, id, &from.id, joins)?)
        }
        _ => None,
    };
    let parameters = if let Some(plan) = query
        && let Some(table) = plan.derived_table()
    {
        let fields = &v.shape(table)["members"];
        plan.bound_members()
            .map(|key| parameter(v, key, &fields[key]))
            .collect::<Result<_, _>>()?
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
    } else if output != UNIT {
        responses.push(response_type(v, output, query)?);
    }
    if matches!(query, Some(Query::SelectOne { .. })) {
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

pub(crate) fn response_type(
    v: &SqlView<'_>,
    output: &str,
    query: Option<&Query>,
) -> Result<String, String> {
    let member = match query {
        Some(Query::Insert {
            table, returning, ..
        }) if v.shape(output)["type"] != "structure" => &v.shape(table)["members"][&returning[0]],
        _ => &Value::Null,
    };
    annotation(v, output, member, false, &|_| false)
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
