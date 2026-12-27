use super::shapes::{
    DERIVED, PRIMARY, TABLE, UNIT, annotation, columns, generated, has, managed_timestamp, members,
    model, parameter, required, target,
};
use super::{Field, Model};
use crate::{View, name};
use serde_json::Value;
use std::collections::BTreeSet;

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

pub(super) fn derive(v: &View<'_>, id: &str) -> Result<(Operation, Option<Model>), String> {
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
                let joins = spec["joins"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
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
        model(v, input, false, None)?.fields
    };

    let mut responses = Vec::new();
    if let Some(model) = &result {
        responses.push(model.name.clone());
    } else if let Some(key) = insert_key {
        responses.push(key);
    } else if output != UNIT {
        responses.push(annotation(v, output, &Value::Null, false)?);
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
    v: &View<'_>,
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

fn parameters(v: &View<'_>, op: &str, table: &str, kind: Query) -> Result<Vec<Field>, String> {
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

fn joined_result(v: &View<'_>, op: &str, primary: &str, joins: &[Value]) -> Result<Model, String> {
    let mut result = model(v, primary, false, None)?;
    result.name = format!("{}Result", name(op));
    let mut sources = vec![primary];
    let table_name = |id: &str| {
        v.shape(id)["traits"][TABLE]["name"]
            .as_str()
            .unwrap_or_default()
    };
    let mut aliases = BTreeSet::from([table_name(primary)]);
    for join in joins {
        let id = table_ref(v, op, &join["table"])?;
        let alias = join["tableAlias"]
            .as_str()
            .unwrap_or_else(|| table_name(id));
        if id == primary || !aliases.insert(alias) {
            return Err(format!("{op}: duplicate join table or alias {alias}"));
        }
        if let Some(kind) = join["type"].as_str()
            && !matches!(
                kind.to_ascii_lowercase().as_str(),
                "inner" | "left" | "right" | "full" | "cross"
            )
        {
            return Err(format!("{op}: unknown join type {kind}"));
        }
        result.fields.push(nested_field(v, op, &sources, id)?);
        sources.push(id);
    }
    Ok(result)
}

fn foreign_keys<'a>(v: &'a View<'_>, source: &str, destination: &str) -> Vec<&'a Value> {
    let single_key = members(v.shape(destination))
        .filter(|(_, m)| has(m, PRIMARY))
        .count()
        == 1;
    members(v.shape(source))
        .filter_map(|(_, member)| {
            let fk = &member["traits"]["smithplates.codegen.sql#sqlForeignKey"];
            let explicit = fk["column"]
                .as_str()
                .is_some_and(|column| !column.trim().is_empty());
            (fk["references"] == destination && (explicit || single_key)).then_some(member)
        })
        .collect()
}

fn nested_field(v: &View<'_>, op: &str, sources: &[&str], id: &str) -> Result<Field, String> {
    // The nearest preceding table with a relationship determines orientation.
    for &source in sources.iter().rev() {
        let reverse = foreign_keys(v, id, source);
        let forward = foreign_keys(v, source, id);
        let class = name(id);
        let key = v.strategy.member(class);
        match (reverse.as_slice(), forward.as_slice()) {
            ([], []) => continue,
            ([_], []) => {
                return Ok(Field {
                    name: plural(&key),
                    ty: format!("list[{class}]"),
                });
            }
            ([], [fk]) => {
                return Ok(Field {
                    name: key,
                    ty: if required(fk) {
                        class.to_owned()
                    } else {
                        format!("{class} | None")
                    },
                });
            }
            _ => {
                return Err(format!(
                    "{op}: ambiguous foreign key between {source} and {id}"
                ));
            }
        }
    }
    Err(format!("{op}: missing foreign key for join to {id}"))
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
