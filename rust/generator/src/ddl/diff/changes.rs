use super::super::{
    Dialect, render,
    schema::{self, Column, ColumnType, Table},
};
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
    pub fn compare(old: &'a [Table<'a>], current: &'a [Table<'a>]) -> Result<Self, String> {
        validate_names(old).map_err(|e| format!("migrationDiff baseline: {e}"))?;
        validate_names(current)?;
        let mut prior: BTreeMap<_, _> = old.iter().map(|t| (t.id, t)).collect();
        let mut changes = Self::default();
        for table in current {
            if let Some(before) = prior.remove(table.id) {
                changes.compare_table(before, table);
            } else {
                changes.created.insert(table.id);
                changes.tables.insert(table.id);
                validate_references(table, current)?;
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

    fn compare_table(&mut self, before: &Table<'_>, table: &'a Table<'a>) {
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
                        "generated default changed",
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

            match (previous.and_then(|c| c.index.as_ref()), &column.index) {
                (Some(old), new) if Some(old) != new.as_ref() => {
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

// Snapshot DDL uses unquoted identifiers. Detect collisions before classifying
// a second physical name as a safe addition.
fn identifier(id: &str, name: &str) -> Result<String, String> {
    if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!(
            "{id}: migrationDiff requires simple unquoted SQL identifiers, got {name:?}"
        ));
    }
    Ok(name.to_ascii_lowercase())
}

fn validate_names(tables: &[Table<'_>]) -> Result<(), String> {
    let mut relations = BTreeSet::new();
    let mut enums = BTreeMap::new();
    for table in tables {
        if !relations.insert(identifier(table.id, table.name)?) {
            return Err(format!(
                "{}: duplicate table or index name {}",
                table.id, table.name
            ));
        }
        let mut columns = BTreeSet::new();
        for c in &table.columns {
            let member = format!("{}${}", table.id, c.member);
            if !columns.insert(identifier(&member, c.name)?) {
                return Err(format!(
                    "{}${}: duplicate column name {}",
                    table.id, c.member, c.name
                ));
            }
            if let Some(index) = &c.index {
                let name = index.name(table, c);
                if !relations.insert(identifier(&member, &name)?) {
                    return Err(format!(
                        "{}${}: duplicate table or index name {name}",
                        table.id, c.member
                    ));
                }
            }
            if let ColumnType::StringEnum { id, name, .. } = &c.kind
                && let Some(other) = enums.insert(identifier(id, name)?, id)
                && other != id
            {
                return Err(format!("{id} and {other} map to the same enum type {name}"));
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

fn validate_references(table: &Table<'_>, tables: &[Table<'_>]) -> Result<(), String> {
    for column in &table.columns {
        let Some(fk) = &column.foreign else { continue };
        let parent = tables.iter().find(|t| t.id == fk.id).unwrap();
        let single_key = parent.columns.iter().filter(|c| c.primary).count() == 1;
        if !parent.columns.iter().any(|c| {
            c.name == fk.column
                && (c.primary && single_key || c.index.as_ref().is_some_and(|i| i.unique))
        }) {
            return Err(format!(
                "{}${}: foreign key must reference a primary or unique column, got {}.{}",
                table.id, column.member, fk.table, fk.column
            ));
        }
    }
    Ok(())
}
