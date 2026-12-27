use askama::Template;

pub(super) fn row_args(postgres: bool, named: bool) -> &'static str {
    if named {
        "row: dict[str, object], column: str"
    } else if postgres {
        "row: tuple[object, ...], index: int"
    } else {
        "row: tuple[object, ...] | sqlite3.Row, index: int"
    }
}

#[derive(Template)]
#[template(path = "sql_repo/reader.py.askama", escape = "none")]
struct Reader<'a> {
    reader: &'a str,
    result: &'a str,
    postgres: bool,
    named: bool,
    args: &'a str,
    key: &'a str,
}

pub(super) fn render(reader: &str, postgres: bool, named: bool) -> Result<String, String> {
    Reader {
        reader,
        result: match reader {
            "epoch_seconds" => "datetime",
            "decimal" => "Decimal",
            _ => reader,
        },
        postgres,
        named,
        args: row_args(postgres, named),
        key: if named { "column" } else { "index" },
    }
    .render()
    .map_err(|e| e.to_string())
}

#[derive(Template)]
#[template(path = "sql_repo/bind_timestamp.py.askama", escape = "none")]
struct Timestamp {
    epoch: bool,
    postgres: bool,
}

pub(super) fn timestamp(bind: &str, postgres: bool) -> Result<String, String> {
    Timestamp {
        epoch: bind == "epoch_seconds",
        postgres,
    }
    .render()
    .map_err(|e| e.to_string())
}

pub(super) const NAMED_ROW: &str = include_str!("../../templates/sql_repo/named_row.py");
