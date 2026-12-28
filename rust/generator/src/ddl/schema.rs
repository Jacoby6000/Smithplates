use serde_json::Value;
use std::collections::HashMap;

const TABLE: &str = "smithplates.codegen.sql#sqlTable";
const COLUMN: &str = "smithplates.codegen.sql#sqlColumn";
const COLUMN_INDEX: &str = "smithplates.codegen.sql#sqlColumnIndex";
const PRIMARY: &str = "smithplates.codegen.sql#sqlPrimaryKey";
const FOREIGN: &str = "smithplates.codegen.sql#sqlForeignKey";
const INDEX: &str = "smithplates.codegen.sql#sqlIndex";
const UNIQUE: &str = "smithplates.codegen.sql#sqlUniqueIndex";
const AUTO_UUID: &str = "smithplates.codegen.sql#sqlAutoUuid";
const AUTO_INCREMENT: &str = "smithplates.codegen.sql#sqlAutoIncrement";
const CREATED: &str = "smithplates.codegen.sql#sqlCreatedTimestamp";
const UPDATED: &str = "smithplates.codegen.sql#sqlUpdatedTimestamp";
const VARCHAR: &str = "smithplates.codegen.sql#sqlVarchar";
const UUID: &str = "smithplates.codegen.sql#sqlUuid";
const JSON: &str = "smithplates.codegen.sql#sqlJson";
const TIMESTAMP_FORMAT: &str = "smithy.api#timestampFormat";

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Revision {
    #[default]
    Legacy,
    Current,
}

pub(crate) struct Table<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub columns: Vec<Column<'a>>,
}

pub(crate) struct Column<'a> {
    pub member: &'a str,
    pub name: &'a str,
    /// Keep the effective Smithy target separate from physical type equality.
    pub type_target: &'a str,
    pub kind: ColumnType<'a>,
    pub nullable: bool,
    pub primary: bool,
    pub generation: Option<Generation>,
    pub index: Option<Index<'a>>,
    pub foreign: Option<ForeignKey<'a>>,
}

pub(crate) struct Index<'a> {
    pub name: Option<&'a str>,
    pub unique: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ForeignKey<'a> {
    pub id: &'a str,
    pub table: &'a str,
    pub column: &'a str,
}

#[derive(PartialEq, Eq)]
pub(crate) enum Generation {
    Uuid,
    Increment,
    Timestamp { created: bool, updated: bool },
}

#[derive(PartialEq, Eq)]
pub(crate) enum ColumnType<'a> {
    Text,
    Integer,
    BigInt,
    DateTime,
    EpochSeconds,
    Boolean,
    Uuid,
    Json,
    Blob,
    Varchar(i32),
    StringEnum {
        id: &'a str,
        name: String,
        values: Vec<&'a str>,
    },
    IntEnum(Vec<i32>),
}

fn nonblank(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.trim().is_empty())
}

fn integer(value: &Value) -> Option<i32> {
    value.as_i64()?.try_into().ok()
}

fn column_name<'a>(name: &'a str, member: &'a Value) -> &'a str {
    nonblank(&member["traits"][COLUMN]["name"]).unwrap_or(name)
}

fn is_table(shape: &Value) -> bool {
    shape["type"] == "structure" && shape["traits"].get(TABLE).is_some()
}

fn missing_key(id: &str, table: &str) -> String {
    format!("Structure {id} mapped to table '{table}' has no @sqlPrimaryKey member")
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, member)| (name.as_str(), member))
}

fn ordered_members<'a>(id: &str, shape: &'a Value) -> Result<Vec<(&'a str, &'a Value)>, String> {
    let mut ordered = Vec::new();
    for (name, member) in members(shape) {
        let traits = &member["traits"];
        let weight =
            if let Some(order) = traits.get(COLUMN_INDEX) {
                Some(integer(&order["index"]).ok_or_else(|| {
                    format!("Invalid @sqlColumnIndex index on {id} member '{name}'")
                })?)
            } else if traits.get(UPDATED).is_some() {
                Some(i32::MAX)
            } else if traits.get(CREATED).is_some() {
                Some(i32::MAX - 1)
            } else {
                None
            };
        ordered.push((weight, name, member));
    }
    // Stable sort: unweighted columns retain declaration order and precede all weights.
    ordered.sort_by_key(|item| item.0);
    for group in ordered.chunk_by(|a, b| a.0 == b.0) {
        if let Some(weight) = group[0].0
            && group.len() > 1
        {
            let mut names: Vec<_> = group.iter().map(|item| item.1).collect();
            names.sort_unstable();
            return Err(format!(
                "Duplicate @sqlColumnIndex value {weight} on {id} members {}",
                names.join(", ")
            ));
        }
    }
    Ok(ordered
        .into_iter()
        .map(|(_, name, member)| (name, member))
        .collect())
}

fn enum_type<'a>(id: &'a str, target: &'a Value) -> Result<ColumnType<'a>, String> {
    let mut variants: Vec<_> = members(target).collect();
    variants.sort_unstable_by_key(|(name, _)| *name);
    if target["type"] == "intEnum" {
        let values = variants
            .into_iter()
            .map(|(name, member)| {
                integer(&member["traits"]["smithy.api#enumValue"])
                    .ok_or_else(|| format!("Invalid integer enum value on {id}${name}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(ColumnType::IntEnum(values))
    } else {
        let values = variants
            .into_iter()
            .map(|(name, member)| {
                member["traits"]["smithy.api#enumValue"]
                    .as_str()
                    .unwrap_or(name)
            })
            .collect();
        Ok(ColumnType::StringEnum {
            id,
            name: id.replace(['.', '-', '#'], "_").to_ascii_lowercase(),
            values,
        })
    }
}

fn effective<'a>(shapes: &'a Value, member: &'a Value, key: &str) -> Option<&'a Value> {
    member["traits"].get(key).or_else(|| {
        let id = member["target"].as_str()?;
        shapes[id]["traits"].get(key)
    })
}

fn stored_uuid(shapes: &Value, member: &Value, revision: Revision) -> bool {
    declared_uuid(shapes, member)
        && (revision == Revision::Current
            || (member["traits"].get(JSON).is_none()
                && effective(shapes, member, VARCHAR).is_none()))
}

fn column_type<'a>(
    model: &'a Value,
    member: &'a Value,
    table: &str,
    name: &str,
    revision: Revision,
) -> Result<ColumnType<'a>, String> {
    let id = member["target"].as_str().unwrap_or_default();
    let target = &model["shapes"][id];
    let kind = target["type"].as_str().unwrap_or_default();
    let traits = &member["traits"];
    let varchar = effective(&model["shapes"], member, VARCHAR);
    if stored_uuid(&model["shapes"], member, revision) {
        if kind != "string" {
            return Err(format!(
                "@sqlUuid on table '{table}' member '{name}' requires a string target, got {id}"
            ));
        }
        if traits.get(JSON).is_some() || varchar.is_some() {
            return Err(format!(
                "@sqlUuid on table '{table}' member '{name}' conflicts with @sqlVarchar or @sqlJson"
            ));
        }
        return Ok(ColumnType::Uuid);
    }
    if traits.get(JSON).is_some() {
        return match kind {
            "list" | "map" | "structure" | "union" | "document" => Ok(ColumnType::Json),
            _ => Err(format!(
                "@sqlJson on table '{table}' member '{name}' requires a list, map, structure, union, or document target, got {id}"
            )),
        };
    }
    if let Some(varchar) = varchar {
        if kind != "string" {
            return Err(format!(
                "@sqlVarchar on table '{table}' member '{name}' requires a string target, got {id}"
            ));
        }
        return integer(&varchar["maxLength"])
            .map(ColumnType::Varchar)
            .ok_or_else(|| {
                format!("Invalid @sqlVarchar maxLength on table '{table}' member '{name}'")
            });
    }
    match kind {
        "string" => Ok(ColumnType::Text),
        "integer" => Ok(ColumnType::Integer),
        "long" => Ok(ColumnType::BigInt),
        "boolean" => Ok(ColumnType::Boolean),
        "document" => Ok(ColumnType::Json),
        "blob" => Ok(ColumnType::Blob),
        "enum" | "intEnum" => enum_type(id, target),
        "timestamp" => match effective(&model["shapes"], member, TIMESTAMP_FORMAT) {
            None => Ok(ColumnType::DateTime),
            Some(format) if format == "date-time" => Ok(ColumnType::DateTime),
            Some(format) if format == "epoch-seconds" => Ok(ColumnType::EpochSeconds),
            Some(format) if format == "http-date" => {
                Err("@timestampFormat \"http-date\" is not supported for SQL columns".into())
            }
            _ => Err("Unsupported @timestampFormat value".into()),
        },
        _ => Err(format!(
            "Unsupported SQL column target {id} for table '{table}' member '{name}'"
        )),
    }
}

type ReferenceKey<'a> = (&'a str, Option<&'a str>);
type Reference<'a> = (ForeignKey<'a>, Option<&'a Value>);

fn reference_key(foreign: &Value) -> ReferenceKey<'_> {
    (
        foreign["references"].as_str().unwrap_or_default(),
        nonblank(&foreign["column"]),
    )
}

fn reference<'a>(
    _sources: &UuidSources<'_>,
    shapes: &'a Value,
    source: &str,
    name: &str,
    (id, requested): ReferenceKey<'a>,
) -> Result<Reference<'a>, String> {
    let target = &shapes[id];
    if !is_table(target) {
        return Err(format!(
            "Invalid foreign key reference '{id}' on {source} member '{name}'"
        ));
    }
    let table = nonblank(&target["traits"][TABLE]["name"])
        .unwrap_or_else(|| id.rsplit('#').next().unwrap_or(id));
    #[cfg(test)]
    _sources.scans.set(_sources.scans.get() + 1);
    let (column, member) = if let Some(column) = requested {
        // An explicit physical column without a matching member uses the source type.
        let member = members(target)
            .find_map(|(key, member)| (column_name(key, member) == column).then_some(member));
        (column, member)
    } else {
        let mut keys = members(target).filter(|(_, m)| m["traits"].get(PRIMARY).is_some());
        let (key, member) = keys
            .next()
            .filter(|_| keys.next().is_none())
            .ok_or_else(|| missing_key(id, table))?;
        (column_name(key, member), Some(member))
    };
    Ok((ForeignKey { id, table, column }, member))
}

fn declared_uuid(shapes: &Value, member: &Value) -> bool {
    member["traits"].get(AUTO_UUID).is_some() || effective(shapes, member, UUID).is_some()
}

type ColumnId<'a> = (&'a str, &'a str);
type Resolution<'a> = (ColumnId<'a>, Option<&'a Value>);

/// Terminal UUID source by physical column. A negative entry preserves the
/// immediate target's storage type, even when a later hop has another type.
pub(crate) struct UuidSources<'a> {
    revision: Revision,
    // Keep the immediate constraint and this revision's storage member together.
    // An unmatched column must fall back to each referring member separately.
    references: HashMap<ReferenceKey<'a>, Reference<'a>>,
    #[cfg(test)]
    pub(super) scans: std::cell::Cell<usize>,
    columns: HashMap<ColumnId<'a>, Option<&'a Value>>,
}

impl Default for UuidSources<'_> {
    fn default() -> Self {
        Self::new(Revision::Current)
    }
}

impl<'a> UuidSources<'a> {
    pub(super) fn new(revision: Revision) -> Self {
        Self {
            revision,
            references: HashMap::new(),
            #[cfg(test)]
            scans: std::cell::Cell::new(0),
            columns: HashMap::new(),
        }
    }

    pub(super) fn resolve<'m>(
        &self,
        shapes: &'m Value,
        immediate: &'m Value,
    ) -> (&'m Value, Vec<Resolution<'m>>)
    where
        'a: 'm,
    {
        // Legacy DDL copied the immediate member's traits, even if that
        // member inherited a different physical type from its own FK.
        if self.revision == Revision::Legacy {
            return (immediate, Vec::new());
        }
        let mut member = immediate;
        let mut path: Vec<Resolution<'m>> = Vec::new();
        let mut seen = HashMap::new();
        let uuid = |m| declared_uuid(shapes, m).then_some(m);
        let (source, prefix) = loop {
            let Some(fk) = member["traits"].get(FOREIGN) else {
                break (uuid(member), path.len());
            };
            let Ok((target, Some(next))) = reference(self, shapes, "", "", reference_key(fk))
            else {
                break (uuid(member), path.len());
            };
            let key = (target.id, target.column);
            if let Some(&source) = self.columns.get(&key) {
                break (source, path.len());
            }
            if let Some(start) = seen.insert(key, path.len()) {
                // A walk stops immediately before revisiting its first cycle
                // column. Each starting point has a different predecessor.
                let source = uuid(member);
                let mut last = source;
                for (_, column) in &mut path[start..] {
                    last = std::mem::replace(column, last);
                }
                break (source, start);
            }
            path.push((key, uuid(next)));
            member = next;
        };
        for (_, column) in &mut path[..prefix] {
            *column = source;
        }
        (source.unwrap_or(immediate), path)
    }

    fn record(
        &mut self,
        shapes: &'a Value,
        id: &str,
        name: &str,
        fk: &'a Value,
    ) -> Result<Reference<'a>, String> {
        let key = reference_key(fk);
        if let Some(&cached) = self.references.get(&key) {
            return Ok(cached);
        }
        let (foreign, target) = reference(self, shapes, id, name, key)?;
        let source = target.map(|immediate| {
            let (source, path) = self.resolve(shapes, immediate);
            self.columns.extend(path);
            source
        });
        self.references.insert(key, (foreign, source));
        Ok((foreign, source))
    }

    pub(crate) fn uuid_member(&self, shapes: &Value, member: &Value) -> bool {
        let Some(fk) = member["traits"].get(FOREIGN) else {
            return declared_uuid(shapes, member);
        };
        let key = reference_key(fk);
        let source = match self.references.get(&key) {
            Some((_, source)) => *source,
            None => reference(self, shapes, "", "", key)
                .ok()
                .and_then(|(_, target)| target)
                .map(|m| self.resolve(shapes, m).0),
        };
        stored_uuid(shapes, source.unwrap_or(member), self.revision)
    }
}

fn extract_table<'a>(
    model: &'a Value,
    id: &'a str,
    shape: &'a Value,
    sources: &mut UuidSources<'a>,
) -> Result<Table<'a>, String> {
    let members = ordered_members(id, shape)?;
    let mut errors = Vec::new();
    for (name, member) in &members {
        let traits = &member["traits"];
        if traits.get(INDEX).is_some() && traits.get(UNIQUE).is_some() {
            errors.push(format!(
                "sqlIndex and sqlUniqueIndex on {id} member '{name}' are mutually exclusive"
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let table = nonblank(&shape["traits"][TABLE]["name"])
        .ok_or_else(|| format!("Missing sqlTable.name on structure {id}"))?;
    let mut columns = Vec::new();
    let mut reference_errors = Vec::new();
    for (key, member) in members {
        let traits = &member["traits"];
        let name = column_name(key, member);
        let (foreign, type_member) = match traits.get(FOREIGN) {
            Some(fk) => match sources.record(&model["shapes"], id, name, fk) {
                Ok((foreign, source)) => (Some(foreign), source.unwrap_or(member)),
                Err(message) => {
                    reference_errors.push(message);
                    (None, member)
                }
            },
            None => (None, member),
        };
        let kind = match column_type(model, type_member, table, name, sources.revision) {
            Ok(kind) => kind,
            Err(message) => {
                errors.push(message);
                continue;
            }
        };
        // A legacy FK used the referenced column's storage even with a local UUID.
        if sources.revision == Revision::Current
            && foreign.is_some()
            && !matches!(kind, ColumnType::Uuid)
            && declared_uuid(&model["shapes"], member)
        {
            errors.push(format!(
                "Incompatible UUID foreign key on {id} member '{key}'"
            ));
        }
        let primary = traits.get(PRIMARY).is_some();
        let generation = if traits.get(AUTO_UUID).is_some() {
            Some(Generation::Uuid)
        } else if traits.get(AUTO_INCREMENT).is_some() {
            Some(Generation::Increment)
        } else if traits.get(CREATED).is_some() || traits.get(UPDATED).is_some() {
            Some(Generation::Timestamp {
                created: traits.get(CREATED).is_some(),
                updated: traits.get(UPDATED).is_some(),
            })
        } else {
            None
        };
        let index = traits
            .get(INDEX)
            .or_else(|| traits.get(UNIQUE))
            .map(|index| Index {
                name: nonblank(&index["name"]),
                unique: traits.get(UNIQUE).is_some(),
            });
        columns.push(Column {
            member: key,
            name,
            type_target: type_member["target"].as_str().unwrap_or_default(),
            kind,
            nullable: !primary
                && traits.get("smithy.api#required").is_none()
                && generation.is_none(),
            primary,
            generation,
            index,
            foreign,
        });
    }
    errors.extend(reference_errors);
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    if !columns.iter().any(|c| c.primary) {
        return Err(missing_key(id, table));
    }
    Ok(Table {
        id,
        name: table,
        columns,
    })
}

pub(super) fn extract<'a>(
    model: &'a Value,
    sources: &mut UuidSources<'a>,
) -> Result<Vec<Table<'a>>, String> {
    let shapes = model["shapes"]
        .as_object()
        .ok_or("Expected a Smithy shapes object")?;
    let mut tables = Vec::new();
    let mut errors = Vec::new();
    for (id, shape) in shapes.iter().filter(|(_, shape)| is_table(shape)) {
        match extract_table(model, id, shape, sources) {
            Ok(table) => tables.push(table),
            Err(message) => errors.push(message),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    tables.sort_by_key(|table| (table.name, table.id));
    Ok(tables)
}

/// Emit whole dependency levels in name order. Self references impose no order;
/// append the cyclic remainder, including its dependents, in name order.
pub(super) fn render_order(tables: &[Table<'_>]) -> Vec<usize> {
    let positions: HashMap<_, _> = tables.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
    let mut pending = vec![0; tables.len()];
    let mut dependents = vec![Vec::new(); tables.len()];
    let mut ready = Vec::new();
    for (i, table) in tables.iter().enumerate() {
        for fk in table.columns.iter().filter_map(|c| c.foreign.as_ref()) {
            if fk.id != table.id {
                dependents[positions[fk.id]].push(i);
                pending[i] += 1;
            }
        }
        if pending[i] == 0 {
            ready.push(i);
        }
    }
    let mut order = Vec::with_capacity(tables.len());
    while !ready.is_empty() {
        ready.sort_unstable();
        for i in std::mem::take(&mut ready) {
            order.push(i);
            for &child in &dependents[i] {
                pending[child] -= 1;
                if pending[child] == 0 {
                    ready.push(child);
                }
            }
        }
    }
    order.extend((0..tables.len()).filter(|&i| pending[i] > 0));
    order
}
