use super::super::{
    Dialect, render,
    schema::{self, Column, ColumnType, Generation, Table},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Changes<'a> {
    pub tables: BTreeSet<&'a str>,
    pub unsafe_changes: Vec<String>,
    created: BTreeSet<&'a str>,
    columns: Vec<(&'a Table<'a>, &'a Column<'a>)>,
    indexes: Vec<String>,
}

impl<'a> Changes<'a> {
    pub fn compare(
        old: &'a [Table<'a>],
        current: &'a [Table<'a>],
        baseline: &Value,
        model: &Value,
        postgres: bool,
    ) -> Result<Self, String> {
        validate_names(old, postgres).map_err(|e| format!("migrationDiff baseline: {e}"))?;
        validate_names(current, postgres)?;
        let mut prior: BTreeMap<_, _> = old.iter().map(|t| (t.id, t)).collect();
        let mut changes = Self::default();
        for table in current {
            if let Some(before) = prior.remove(table.id) {
                changes.compare_table(before, table, baseline, model);
            } else {
                changes.created.insert(table.id);
                changes.tables.insert(table.id);
                validate_references(table, current, postgres)?;
            }
        }
        for id in prior.keys() {
            changes.reject(id, format!("{id}: dropping a table loses its rows"));
        }
        Ok(changes)
    }

    fn reject(&mut self, id: &'a str, reason: String) {
        self.tables.insert(id);
        self.unsafe_changes.push(reason);
    }

    fn compare_table(
        &mut self,
        before: &Table<'_>,
        table: &'a Table<'a>,
        baseline: &Value,
        model: &Value,
    ) {
        let id = table.id;
        if before.name != table.name {
            self.reject(
                id,
                format!(
                    "{id}: table rename from {} to {} requires explicit SQL",
                    before.name, table.name
                ),
            );
        }
        let mut prior: BTreeMap<_, _> = before.columns.iter().map(|c| (c.member, c)).collect();
        // ALTER TABLE ADD COLUMN appends. An existing column cannot move
        // relative to its peers without a rebuild.
        let mut order = before.columns.iter().map(|c| c.member);
        for c in &table.columns {
            if prior.contains_key(c.member) && !order.any(|name| name == c.member) {
                self.reject(id, format!("{id}${}: existing column order changed; rebuild the table or restore its original order", c.member));
                break;
            }
        }
        let primary = |c: &&Column<'_>| c.primary;
        if before
            .columns
            .iter()
            .filter(primary)
            .map(|c| c.member)
            .ne(table.columns.iter().filter(primary).map(|c| c.member))
        {
            self.reject(id, format!("{id}: primary key membership or order changed"));
        }
        for column in &table.columns {
            let member = column.member;
            let previous = prior.remove(member);
            if let Some(old) = previous {
                if old.kind == column.kind
                    && (column.kind == ColumnType::Json || column.foreign.is_some())
                    && reader_changed(baseline, model, id, member)
                {
                    let kind = if column.kind == ColumnType::Json {
                        "persisted JSON shape"
                    } else {
                        "foreign key member type or enum"
                    };
                    self.reject(
                        id,
                        format!("{id}${member}: {kind} changed; verify or convert existing values"),
                    );
                }
                for (changed, reason) in [
                    (
                        old.name != column.name,
                        "column rename requires explicit SQL",
                    ),
                    (
                        old.kind != column.kind,
                        "column type or enum changed; convert existing values",
                    ),
                    (
                        old.nullable != column.nullable,
                        "nullability changed; check existing rows",
                    ),
                    (
                        old.generation != column.generation,
                        "generated default or managed timestamp behavior changed",
                    ),
                    (
                        old.foreign != column.foreign,
                        "foreign key changed; verify references",
                    ),
                ] {
                    if changed {
                        self.reject(id, format!("{id}${member}: {reason}"));
                    }
                }
            } else if !column.nullable {
                self.reject(
                    id,
                    format!("{id}${member}: adding a non-null column requires a backfill"),
                );
            } else if column.foreign.is_some() {
                self.reject(
                    id,
                    format!("{id}${member}: adding a foreign key requires constraint DDL"),
                );
            } else {
                self.tables.insert(id);
                self.columns.push((table, column));
            }

            let existing = previous.and_then(|c| c.index.as_ref().map(|index| (index, c)));
            match (existing, &column.index) {
                (Some((old, prior)), Some(new))
                    if old.unique == new.unique
                        && old
                            .name(before, prior)
                            .eq_ignore_ascii_case(&new.name(table, column)) => {}
                (Some(_), _) => {
                    self.reject(id, format!("{id}${member}: index removed or changed"));
                }
                (None, Some(index)) if previous.is_some() && index.unique => {
                    self.reject(id, format!("{id}${member}: unique index requires checking existing values for duplicates"));
                }
                (None, Some(index)) => {
                    self.tables.insert(id);
                    self.indexes.push(index.create(table, column));
                }
                _ => {}
            }
        }
        for member in prior.keys() {
            self.reject(
                id,
                format!("{id}${member}: dropping or renaming a column risks data loss"),
            );
        }
    }

    pub fn render(&self, dialect: Dialect, old: &[Table<'_>], tables: &[Table<'_>]) -> String {
        let mut statements = Vec::new();
        if dialect == Dialect::Postgres {
            let existing = render::enums(old);
            for (name, (id, values)) in render::enums(tables) {
                if !existing.contains_key(name) {
                    statements.push(render::create_enum(name, id, values));
                }
            }
        }
        for (table, column) in &self.columns {
            statements.push(format!(
                "-- {}${}\nALTER TABLE {} ADD COLUMN {};",
                table.id,
                column.member,
                table.name,
                dialect.column(column)
            ));
        }
        statements.extend(self.indexes.iter().cloned());
        for i in schema::render_order(tables) {
            let table = &tables[i];
            if self.created.contains(table.id) {
                statements.push(dialect.create_table(table));
                statements.extend(render::indexes(table));
            }
        }
        if dialect == Dialect::Postgres {
            for table in tables.iter().filter(|t| self.created.contains(t.id)) {
                statements.extend(render::constraints(table));
            }
        }
        statements.join("\n\n")
    }
}

// JSON storage and inherited foreign-key types can hide changes to the
// generated reader. Ignore documentation and member order.
fn reader_changed(old: &Value, new: &Value, table: &str, member: &str) -> bool {
    let mut pending = vec![(
        &old["shapes"][table]["members"][member],
        &new["shapes"][table]["members"][member],
    )];
    let mut visited = BTreeSet::new();
    while let Some((before, after)) = pending.pop() {
        if before["target"] != after["target"]
            || schema::uuid_member(&old["shapes"], before)
                != schema::uuid_member(&new["shapes"], after)
            || ["smithy.api#required", "smithy.api#enumValue"]
                .iter()
                .any(|key| before["traits"][key] != after["traits"][key])
        {
            return true;
        }
        let Some(id) = after["target"].as_str() else {
            continue;
        };
        let (a, b) = (&old["shapes"][id], &new["shapes"][id]);
        if a["type"] == "timestamp" && timestamp_format(before, a) != timestamp_format(after, b) {
            return true;
        }
        if !visited.insert(id) {
            continue;
        }
        if a["type"] != b["type"]
            || a["traits"]["smithy.api#sparse"] != b["traits"]["smithy.api#sparse"]
        {
            return true;
        }
        for slot in ["key", "value", "member"] {
            if a.get(slot).is_some() || b.get(slot).is_some() {
                pending.push((&a[slot], &b[slot]));
            }
        }
        let am = a["members"].as_object();
        let bm = b["members"].as_object();
        if am.map(|m| m.len()) != bm.map(|m| m.len()) {
            return true;
        }
        for (key, field) in am.into_iter().flatten() {
            let Some(other) = b["members"].get(key) else {
                return true;
            };
            pending.push((field, other));
        }
    }
    false
}

fn timestamp_format<'a>(member: &'a Value, target: &'a Value) -> &'a str {
    let key = "smithy.api#timestampFormat";
    member["traits"][key]
        .as_str()
        .or_else(|| target["traits"][key].as_str())
        .unwrap_or("date-time")
}

// Snapshot DDL uses unquoted identifiers. Detect collisions before classifying
// a second physical name as a safe addition.
fn identifier(id: &str, name: &str, postgres: bool) -> Result<String, String> {
    if postgres && name.len() > 63 {
        return Err(format!(
            "{id}: PostgreSQL identifier {name:?} exceeds 63 bytes; use a shorter name"
        ));
    }
    if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!(
            "{id}: migrationDiff requires simple unquoted SQL identifiers, got {name:?}"
        ));
    }
    Ok(name.to_ascii_lowercase())
}

fn validate_names(tables: &[Table<'_>], postgres: bool) -> Result<(), String> {
    let mut relations = BTreeSet::new();
    let mut enums = BTreeMap::new();
    let mut relation = |owner: &str, name: &str| {
        if relations.insert(identifier(owner, name, postgres)?) {
            Ok(())
        } else {
            Err(format!(
                "{owner}: duplicate table, index or sequence name {name}"
            ))
        }
    };
    for table in tables {
        relation(table.id, table.name)?;
        if postgres {
            relation(table.id, &format!("{}_pkey", table.name))?;
        }
        let mut columns = BTreeSet::new();
        for c in &table.columns {
            let member = format!("{}${}", table.id, c.member);
            if !columns.insert(identifier(&member, c.name, postgres)?) {
                return Err(format!(
                    "{}${}: duplicate column name {}",
                    table.id, c.member, c.name
                ));
            }
            if let Some(index) = &c.index {
                relation(&member, &index.name(table, c))?;
            }
            if !postgres {
                continue;
            }
            if c.generation == Some(Generation::Increment) {
                relation(&member, &format!("{}_{}_seq", table.name, c.name))?;
            }
            if c.foreign.is_some() {
                identifier(&member, &format!("fk_{}_{}", table.name, c.name), postgres)?;
            }
            if let ColumnType::StringEnum { id, name, values } = &c.kind {
                if values
                    .iter()
                    .any(|value| value.len() > 63 || value.contains('\0'))
                {
                    return Err(format!(
                        "{id}: PostgreSQL enum labels must fit in 63 bytes and contain no NUL"
                    ));
                }
                if let Some(other) = enums.insert(identifier(id, name, postgres)?, id)
                    && other != id
                {
                    return Err(format!("{id} and {other} map to the same enum type {name}"));
                }
            }
        }
    }
    for (name, id) in enums {
        if tables
            .iter()
            .any(|table| table.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!(
                "{id}: enum type {name} conflicts with a table name"
            ));
        }
    }
    Ok(())
}

fn validate_references(
    table: &Table<'_>,
    tables: &[Table<'_>],
    postgres: bool,
) -> Result<(), String> {
    for column in &table.columns {
        let Some(fk) = &column.foreign else { continue };
        let parent = tables.iter().find(|t| t.id == fk.id).unwrap();
        let single_key = parent.columns.iter().filter(|c| c.primary).count() == 1;
        let Some(target) = parent.columns.iter().find(|c| {
            c.name.eq_ignore_ascii_case(fk.column)
                && (c.primary && single_key || c.index.as_ref().is_some_and(|i| i.unique))
        }) else {
            return Err(format!(
                "{}${}: foreign key must reference a primary or unique column, got {}.{}",
                table.id, column.member, fk.table, fk.column
            ));
        };
        if postgres
            && Dialect::Postgres.storage(&column.kind) != Dialect::Postgres.storage(&target.kind)
        {
            return Err(format!(
                "{}${}: PostgreSQL foreign key type differs from {}${}; explicitly match the referenced SQL type along the foreign key chain",
                table.id, column.member, parent.id, target.member
            ));
        }
    }
    Ok(())
}
