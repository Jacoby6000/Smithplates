use super::*;
use crate::neutral::resolve_member_type;
use std::collections::BTreeSet;

fn text(node: &Value) -> Option<&str> {
    node.as_str().filter(|s| !s.trim().is_empty())
}

fn physical<'a>(key: &'a str, member: &'a Value) -> &'a str {
    sql(member, "sqlColumn")
        .and_then(|c| text(&c["name"]))
        .unwrap_or(key)
}

fn foreign_key(model: &Value, member: &Value, fk: &Value) -> Result<ForeignKey, String> {
    let table = fk["references"]
        .as_str()
        .ok_or("missing foreign key reference")?;
    let target = &model["shapes"][table];
    let column = match text(&fk["column"]) {
        Some(name) => name,
        None => {
            let (key, field) = members(target)
                .find(|(_, m)| sql(m, "sqlPrimaryKey").is_some())
                .ok_or_else(|| format!("missing primary key on {table}"))?;
            physical(key, field)
        }
    };
    Ok(ForeignKey {
        table: table.to_owned(),
        column: column.to_owned(),
        unique: sql(member, "sqlUniqueIndex").is_some(),
    })
}

pub(super) fn tables(model: &Value) -> Result<BTreeMap<String, Table>, String> {
    let mut tables = BTreeMap::new();
    for (id, shape) in model["shapes"].as_object().ok_or("missing shapes")? {
        let Some(spec) = shape["traits"].get("smithplates.codegen.sql#sqlTable") else {
            continue;
        };
        if shape["type"] != "structure" {
            return Err(format!("sqlTable on {id} requires a structure"));
        }
        let name = text(&spec["name"])
            .ok_or_else(|| format!("Missing sqlTable.name on structure {id}"))?;
        let mut columns = Vec::new();
        for (key, member) in members(shape) {
            let target = member["target"]
                .as_str()
                .ok_or_else(|| format!("{id}${key}: missing target"))?;
            let traits = &member["traits"];
            let primary = traits
                .get("smithplates.codegen.sql#sqlPrimaryKey")
                .is_some();
            let required = traits.get("smithy.api#required").is_some();
            let generation = [
                ("smithplates.codegen.sql#sqlAutoUuid", Generation::AutoUuid),
                (
                    "smithplates.codegen.sql#sqlAutoIncrement",
                    Generation::AutoIncrement,
                ),
                (
                    "smithplates.codegen.sql#sqlCreatedTimestamp",
                    Generation::CreatedTimestamp,
                ),
                (
                    "smithplates.codegen.sql#sqlUpdatedTimestamp",
                    Generation::UpdatedTimestamp,
                ),
            ]
            .into_iter()
            .find_map(|(key, kind)| traits.get(key).map(|_| kind));
            let weight = traits
                .get("smithplates.codegen.sql#sqlColumnIndex")
                .and_then(|s| s["index"].as_i64())
                .or(match generation {
                    Some(Generation::CreatedTimestamp) => Some(i64::from(i32::MAX) - 1),
                    Some(Generation::UpdatedTimestamp) => Some(i64::from(i32::MAX)),
                    _ => None,
                });
            let optional = !required && !primary && generation.is_none();
            let ty = resolve_member_type(model, member, optional)
                .map_err(|e| format!("{id}${key}: {e}"))?;
            columns.push((
                weight,
                Column {
                    member: key.to_owned(),
                    name: physical(key, member).to_owned(),
                    target: target.to_owned(),
                    ty,
                    primary,
                    required,
                    generation,
                    foreign_key: traits
                        .get("smithplates.codegen.sql#sqlForeignKey")
                        .map(|fk| foreign_key(model, member, fk))
                        .transpose()?,
                    json: traits.get("smithplates.codegen.sql#sqlJson").is_some()
                        || model["shapes"][target]["type"] == "document",
                },
            ));
        }
        columns.sort_by_key(|(weight, _)| *weight);
        tables.insert(
            id.clone(),
            Table {
                id: id.clone(),
                name: name.to_owned(),
                columns: columns.into_iter().map(|(_, column)| column).collect(),
            },
        );
    }
    Ok(tables)
}

impl Table {
    pub fn member(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.member == name)
    }

    pub fn keys(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|c| c.primary)
    }
}

impl Schema {
    pub(super) fn table(&self, id: &str) -> Result<&Table, String> {
        self.tables
            .get(id)
            .ok_or_else(|| format!("references invalid @sqlTable '{id}'"))
    }

    pub(super) fn required_cycle(&self, start: &Table) -> bool {
        let mut visited = BTreeSet::new();
        let mut pending = vec![start];
        while let Some(table) = pending.pop() {
            if !visited.insert(&table.id) {
                continue;
            }
            for fk in table
                .columns
                .iter()
                .filter(|c| !matches!(c.ty, NeutralType::Optional(_)))
                .filter_map(|c| c.foreign_key.as_ref())
            {
                if fk.table == start.id {
                    return true;
                }
                if let Some(target) = self.tables.get(&fk.table) {
                    pending.push(target);
                }
            }
        }
        false
    }
}

pub(super) fn service(model: &Value, service: &Service) -> Result<SqlService, String> {
    let id = &service.id;
    let shape = &model["shapes"][id];
    let mut errors = Vec::new();
    let version = shape["version"].as_str().unwrap_or_default();
    if version.is_empty() {
        errors.push(format!(
            "sqlService on {id} requires a non-empty service version"
        ));
    }
    if shape["resources"].as_array().is_some_and(|r| !r.is_empty()) {
        errors.push(format!("sqlService on {id} is invalid: resources are not supported on @sqlService; use @sqlTable structures with member traits instead (resource properties cannot carry @sqlPrimaryKey, @sqlForeignKey, @sqlColumn, etc.)"));
    }
    if service.operations.is_empty() {
        errors.push(format!(
            "sqlService on {id} must declare at least one operation"
        ));
    }
    let mut operations = Vec::new();
    for op in &service.operations {
        match operation(model, op) {
            Ok(op) => operations.push(op),
            Err(reason) => errors.push(format!(
                "sqlService on {id} operation '{}' is invalid: {reason}",
                crate::name(op)
            )),
        }
    }
    if errors.is_empty() {
        Ok(SqlService {
            version: version.to_owned(),
            operations,
        })
    } else {
        Err(errors.join("; "))
    }
}

fn operation(model: &Value, id: &str) -> Result<Operation, String> {
    let op = &model["shapes"][id];
    if op["type"] != "operation" {
        return Err(format!("operation '{id}' is not defined in the model"));
    }
    for slot in ["input", "output"] {
        let target = io(op, slot);
        if op.get(slot).is_some() && !op[slot]["target"].is_string() {
            return Err(format!("invalid {slot} target"));
        }
        if !matches!(target, UNIT | DERIVED) && model["shapes"][target].is_null() {
            return Err(format!(
                "{slot} shape '{target}' is not defined in the model"
            ));
        }
    }
    let mut errors = Vec::new();
    for reference in entries(op, "errors")? {
        let error = reference["target"].as_str().ok_or("invalid error shape")?;
        match model["shapes"][error]["type"].as_str() {
            Some("structure") => errors.push(error.to_owned()),
            Some(_) => return Err(format!("error shape '{error}' must be a structure")),
            None => return Err(format!("error shape '{error}' is not defined in the model")),
        }
    }
    Ok(Operation {
        id: id.to_owned(),
        input: io(op, "input").to_owned(),
        output: io(op, "output").to_owned(),
        errors,
    })
}
