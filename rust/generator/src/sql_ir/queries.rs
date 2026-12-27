use super::*;

const INSERT: &str = "sqlDeriveInsert";
const UPDATE: &str = "sqlDeriveUpdate";
const DELETE: &str = "sqlDeriveDelete";
const ONE: &str = "sqlDeriveSelectOne";
const SELECT: &str = "sqlDeriveSelect";
const PATCH: &str = "sqlUpdate";

pub(super) fn extract(
    model: &Value,
    schema: &Schema,
    id: &str,
    shape: &Value,
) -> Result<Option<Query>, String> {
    let mut traits = [INSERT, UPDATE, DELETE, ONE, SELECT, PATCH]
        .into_iter()
        .filter_map(|key| sql(shape, key).map(|spec| (key, spec)));
    let Some((key, spec)) = traits.next() else {
        return Ok(None);
    };
    if let Some((other, _)) = traits.next() {
        return Err(format!(
            "{id}: @{key} and @{other} cannot describe the same SQL query"
        ));
    }
    let expected = if key == PATCH {
        "structure"
    } else {
        "operation"
    };
    if shape["type"] != expected {
        return Err(format!("{key} on {id} requires a shape of type {expected}"));
    }
    let result = if key == SELECT {
        select::extract(model, schema, shape, spec).map(Query::Select)
    } else {
        derive(model, schema, key, shape, spec)
    };
    result
        .map(Some)
        .map_err(|error| format!("{key} on {id} is invalid: {error}"))
}

fn derive(
    model: &Value,
    schema: &Schema,
    key: &str,
    shape: &Value,
    spec: &Value,
) -> Result<Query, String> {
    let slot = if key == PATCH {
        "tableRef"
    } else {
        "targetTable"
    };
    let id = spec[slot]
        .as_str()
        .ok_or_else(|| format!("missing {slot}"))?;
    let table = schema.table(id)?;
    if key != PATCH && io(shape, "input") != DERIVED {
        return Err(format!(
            "input must be {DERIVED}; codegen expands table-derived members from the @{key} targetTable"
        ));
    }
    let output = io(shape, "output");
    let keys = table.keys().map(|c| c.member.clone()).collect::<Vec<_>>();
    match key {
        INSERT => {
            if schema.required_cycle(table) {
                return Err(format!(
                    "target table '{}' participates in a required foreign-key cycle; derived inserts cannot safely order writes without deferred constraint evaluation",
                    table.name
                ));
            }
            let returning = insert_returning(model, table, output)?;
            let columns = table
                .columns
                .iter()
                .filter(|c| c.generation.is_none())
                .map(|c| c.member.clone())
                .collect();
            Ok(Query::Insert {
                table: id.to_owned(),
                columns,
                returning,
            })
        }
        UPDATE | PATCH => {
            let (set, boolean_member) = if key == PATCH {
                (update_members(shape, table)?, None)
            } else {
                let set = table
                    .columns
                    .iter()
                    .filter(|c| !c.primary && !managed(c))
                    .map(|c| c.member.clone())
                    .collect::<Vec<_>>();
                if set.is_empty() {
                    return Err(format!(
                        "table '{}' has no updatable columns for updateFields",
                        table.name
                    ));
                }
                (set, boolean_output(model, output)?)
            };
            let returning = table
                .columns
                .iter()
                .filter(|c| c.generation == Some(Generation::UpdatedTimestamp))
                .map(|c| c.member.clone())
                .collect();
            Ok(Query::Update {
                table: id.to_owned(),
                set,
                keys,
                returning,
                boolean_member,
            })
        }
        DELETE => Ok(Query::Delete {
            table: id.to_owned(),
            keys,
            boolean_member: boolean_output(model, output)?,
        }),
        ONE => {
            let (from, joins) = joins::resolve(schema, table, None, spec, true)?;
            if joins.is_empty() && output != id {
                return Err(format!(
                    "output must be the target @sqlTable structure '{id}'; got '{output}'"
                ));
            }
            if !joins.is_empty() && output != DERIVED {
                return Err(format!(
                    "output must be {DERIVED} when @sqlDeriveSelectOne declares joins; codegen expands nested join structures"
                ));
            }
            Ok(Query::SelectOne { from, keys, joins })
        }
        _ => Err(format!("unknown SQL query {key}")),
    }
}

fn insert_returning(model: &Value, table: &Table, output: &str) -> Result<Vec<String>, String> {
    let shape = &model["shapes"][output];
    if matches!(output, UNIT | DERIVED) {
        return Err("set output to the primary key target type or to a structure whose members name table columns to RETURNING".into());
    }
    if shape.is_null() {
        return Err(format!(
            "output shape '{output}' is not defined in the model"
        ));
    }
    if shape["type"] == "structure" {
        return members(shape)
            .map(|(key, _)| {
                table.member(key).map(|c| c.member.clone()).ok_or_else(|| {
                    format!("member '{key}' is not a member of table '{}'", table.name)
                })
            })
            .collect();
    }
    // Scalar RETURNING chooses the first matching key in Smithy declaration
    // order, even when @sqlColumnIndex changes the order of the bindings.
    members(&model["shapes"][&table.id])
        .find(|(_, member)| member["target"] == output && sql(member, "sqlPrimaryKey").is_some())
        .map(|(key, _)| vec![key.to_owned()])
        .ok_or_else(|| format!("output type '{output}' does not match a primary key target type"))
}

fn boolean_output(model: &Value, output: &str) -> Result<Option<String>, String> {
    if output == BOOLEAN {
        return Ok(None);
    }
    let shape = &model["shapes"][output];
    let mut fields = members(shape);
    if shape["type"] == "structure"
        && let (Some((key, field)), None) = (fields.next(), fields.next())
        && field["target"] == BOOLEAN
    {
        return Ok(Some(key.to_owned()));
    }
    Err(format!(
        "output must be Boolean or a structure with exactly one Boolean member; got '{output}'"
    ))
}

fn managed(column: &Column) -> bool {
    matches!(
        column.generation,
        Some(Generation::CreatedTimestamp | Generation::UpdatedTimestamp)
    )
}

fn update_members(shape: &Value, table: &Table) -> Result<Vec<String>, String> {
    let mut errors = Vec::new();
    let mut set = Vec::new();
    for (key, _) in members(shape) {
        match table.member(key) {
            None => errors.push(format!(
                "member '{key}' is not a member of table '{}'",
                table.name
            )),
            Some(c) if managed(c) => errors.push(format!(
                "must not include database-managed table '{}' member '{key}'",
                table.name
            )),
            Some(c) if !c.primary => set.push(key.to_owned()),
            _ => {}
        }
    }
    for key in table.keys() {
        if shape["members"].get(&key.member).is_none() {
            errors.push(format!(
                "is missing required table '{}' member '{}'",
                table.name, key.member
            ));
        }
    }
    if set.is_empty() {
        errors.push(format!(
            "is missing required table '{}' member '<non-primary-key member>'",
            table.name
        ));
    }
    if errors.is_empty() {
        Ok(set)
    } else {
        Err(errors.join("; "))
    }
}
