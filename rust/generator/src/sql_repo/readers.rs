use crate::{View, external::Programs, sql_models::SqlView};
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
    function: String,
    reader: &'a str,
    result: &'a str,
    postgres: bool,
    named: bool,
    args: &'a str,
    key: &'a str,
}

crate::expose!(Reader<'_> { function, reader, result, postgres, named, args, key });

pub(super) fn render(
    v: &SqlView<'_>,
    reader: &str,
    postgres: bool,
    named: bool,
    programs: &mut Programs,
) -> Result<String, String> {
    let page = Reader {
        function: v.reader(reader, named),
        reader,
        result: match reader {
            "epoch_seconds" => "datetime",
            "decimal" => "Decimal",
            "uuid" => &format!("{}.UUID", v.uuid_module),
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
struct RequireUuid<'a> {
    module: &'a str,
    require: &'a str,
    bind: &'a str,
    sqlite: bool,
}

crate::expose!(RequireUuid<'_> { module, require, bind, sqlite });

pub(super) fn require_uuid(
    v: &SqlView<'_>,
    postgres: bool,
    programs: &mut Programs,
) -> Result<String, String> {
    programs.page(
        v,
        "sql_repo/require_uuid.py.askama",
        &RequireUuid {
            module: &v.uuid_module,
            require: &v.require_uuid,
            bind: &v.bind_uuid,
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
