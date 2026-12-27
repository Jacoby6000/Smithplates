use crate::{View, external::Programs, sql_models::uuid_module};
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

crate::expose!(Reader<'_> { reader, result, postgres, named, args, key });

pub(super) fn render(
    v: &View<'_>,
    reader: &str,
    postgres: bool,
    named: bool,
    programs: &mut Programs,
) -> Result<String, String> {
    let page = Reader {
        reader,
        result: match reader {
            "epoch_seconds" => "datetime",
            "decimal" => "Decimal",
            "uuid" => &format!("{}.UUID", uuid_module(v)),
            _ => reader,
        },
        postgres,
        named,
        args: row_args(postgres, named),
        key: if named { "column" } else { "index" },
    };
    programs.page(v, "sql_repo/reader.py.askama", &page)
}

#[derive(Template)]
#[template(path = "sql_repo/require_uuid.py.askama", escape = "none")]
struct RequireUuid {
    module: String,
    sqlite: bool,
}

crate::expose!(RequireUuid { module, sqlite });

pub(super) fn require_uuid(
    v: &View<'_>,
    postgres: bool,
    programs: &mut Programs,
) -> Result<String, String> {
    programs.page(
        v,
        "sql_repo/require_uuid.py.askama",
        &RequireUuid {
            module: uuid_module(v),
            sqlite: !postgres,
        },
    )
}

#[derive(Template)]
#[template(path = "sql_repo/bind_timestamp.py.askama", escape = "none")]
struct Timestamp {
    epoch: bool,
    postgres: bool,
}

crate::expose!(Timestamp { epoch, postgres });

pub(super) fn timestamp(
    v: &View<'_>,
    bind: &str,
    postgres: bool,
    programs: &mut Programs,
) -> Result<String, String> {
    let page = Timestamp {
        epoch: bind == "epoch_seconds",
        postgres,
    };
    programs.page(v, "sql_repo/bind_timestamp.py.askama", &page)
}
