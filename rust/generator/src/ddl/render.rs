use super::Dialect::{self, Postgres, Sqlite};
use super::schema::{Column, ColumnType, ForeignKey, Generation, Table};
use std::collections::BTreeMap;

const SQLITE_UUID: &str = "(lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || \
    substr(lower(hex(randomblob(2))),2) || '-' || substr('89ab',abs(random()) % 4 + 1, 1) || \
    substr(lower(hex(randomblob(2))),2) || '-' || lower(hex(randomblob(6))))";

fn literals(values: &[&str]) -> String {
    values
        .iter()
        .map(|s| format!("'{}'", s.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn enum_statements(tables: &[Table<'_>]) -> Vec<String> {
    let mut enums = BTreeMap::new();
    for column in tables.iter().flat_map(|t| &t.columns) {
        if let ColumnType::StringEnum { id, name, values } = &column.kind {
            enums.entry(name).or_insert((id, values));
        }
    }
    enums
        .into_iter()
        .map(|(name, (id, values))| {
            format!(
                "-- {id}\nCREATE TYPE {name} AS ENUM ({});",
                literals(values)
            )
        })
        .collect()
}

fn foreign_key(name: &str, fk: &ForeignKey<'_>) -> String {
    format!(
        "FOREIGN KEY ({name}) REFERENCES {} ({})",
        fk.table, fk.column
    )
}

fn constraints(table: &Table<'_>) -> Vec<String> {
    let mut keys: Vec<_> = table
        .columns
        .iter()
        .filter_map(|c| c.foreign.as_ref().map(|fk| (c, fk)))
        .collect();
    keys.sort_by_key(|(column, _)| column.member);
    keys.into_iter()
        .map(|(column, fk)| {
            let name = table.name;
            format!(
                "-- {}\nALTER TABLE {name}\n    ADD CONSTRAINT fk_{name}_{}\n    {};",
                table.id,
                column.name,
                foreign_key(column.name, fk)
            )
        })
        .collect()
}

fn indexes<'a>(table: &'a Table<'_>) -> impl Iterator<Item = String> + 'a {
    table.columns.iter().filter_map(move |column| {
        let index = column.index.as_ref()?;
        let (prefix, keyword) = if index.unique {
            ("uidx", "UNIQUE ")
        } else {
            ("idx", "")
        };
        let name = index
            .name
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{prefix}_{}_{}", table.name, column.name));
        Some(format!(
            "-- {}\nCREATE {keyword}INDEX {name} ON {} ({});",
            table.id, table.name, column.name
        ))
    })
}

impl Dialect {
    pub(super) fn render(self, tables: &[Table<'_>], order: &[usize]) -> String {
        let mut statements = match self {
            Postgres => enum_statements(tables),
            Sqlite => Vec::new(),
        };
        for &i in order {
            statements.push(self.create_table(&tables[i]));
            statements.extend(indexes(&tables[i]));
        }
        if self == Postgres {
            statements.extend(tables.iter().flat_map(constraints));
        }
        statements.join("\n\n")
    }

    fn create_table(self, table: &Table<'_>) -> String {
        let mut lines = Vec::new();
        let mut primary = Vec::new();
        let mut keys = Vec::new();
        for column in &table.columns {
            let mut line = self.column(column);
            if let Some(fk) = &column.foreign {
                line.push_str(&format!(" /* FK -> {} ({}) */", fk.table, fk.column));
                if self == Sqlite {
                    keys.push(foreign_key(column.name, fk));
                }
            }
            if column.primary && column.generation != Some(Generation::Increment) {
                primary.push(column.name);
            }
            lines.push(line);
        }
        if !primary.is_empty() {
            keys.insert(0, format!("PRIMARY KEY ({})", primary.join(", ")));
        }
        let mut body = lines.join(",\n    ");
        if !keys.is_empty() {
            body.push_str(",\n\n    ");
            body.push_str(&keys.join(",\n    "));
        }
        format!(
            "-- {}\nCREATE TABLE {} (\n    {body}\n);",
            table.id, table.name
        )
    }

    fn column(self, column: &Column<'_>) -> String {
        let name = column.name;
        if column.generation == Some(Generation::Increment) {
            return match self {
                Postgres => format!("{name} INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY"),
                Sqlite => format!("{name} INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT"),
            };
        }
        let mut line = format!("{name} {}", self.storage(&column.kind));
        if !column.nullable {
            line.push_str(" NOT NULL");
        }
        match column.generation {
            Some(Generation::Uuid) => {
                line.push_str(" DEFAULT ");
                line.push_str(match self {
                    Postgres => "gen_random_uuid()",
                    Sqlite => SQLITE_UUID,
                });
            }
            Some(Generation::Timestamp) => {
                line.push_str(" DEFAULT ");
                line.push_str(match (self, &column.kind) {
                    (Postgres, ColumnType::EpochSeconds) => {
                        "ROUND(EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::numeric, 3)"
                    }
                    // SQLite requires parentheses around function calls in DEFAULT expressions.
                    (Sqlite, ColumnType::EpochSeconds) => "(unixepoch('subsec'))",
                    _ => "CURRENT_TIMESTAMP",
                });
            }
            _ => {}
        }
        match &column.kind {
            ColumnType::IntEnum { values, .. } => {
                let values = values
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                line.push_str(&format!(" CHECK({name} IN ({values}))"));
            }
            ColumnType::StringEnum { values, .. } if self == Sqlite => {
                line.push_str(&format!(" CHECK({name} IN ({}))", literals(values)));
            }
            ColumnType::Varchar(length) if self == Sqlite => {
                line.push_str(&format!(" CHECK(length({name}) <= {length})"));
            }
            _ => {}
        }
        line
    }

    fn storage(self, kind: &ColumnType<'_>) -> String {
        use ColumnType::*;
        match (self, kind) {
            (_, Integer | IntEnum { .. }) => "INTEGER",
            (_, BigInt) => "BIGINT",
            (Sqlite, EpochSeconds) => "REAL",
            (Sqlite, Blob) => "BLOB",
            (Sqlite, _) | (Postgres, Text) => "TEXT",
            (Postgres, DateTime) => "TIMESTAMPTZ",
            (Postgres, EpochSeconds) => "DECIMAL(13, 3)",
            (Postgres, Blob) => "BYTEA",
            (Postgres, Json) => "JSONB",
            (Postgres, Uuid) => "UUID",
            (Postgres, Boolean) => "BOOLEAN",
            (Postgres, Varchar(length)) => return format!("VARCHAR({length})"),
            (Postgres, StringEnum { name, .. }) => return name.clone(),
        }
        .into()
    }
}
