use super::{
    Telemetry,
    query::{Kind, Query},
    types::{Column, Type},
};
use crate::{external::Programs, name, sql_models::SqlView};
use askama::Template;
use std::fmt::Write;

impl Column {
    fn bind(&self, v: &SqlView<'_>, postgres: bool) -> String {
        let key = &self.member;
        if self.json {
            let bind = format!("_json_bind_{}({key})", self.ty.helper());
            if self.optional && matches!(self.ty, Type::Model(_)) {
                format!("None if {key} is None else {bind}")
            } else {
                bind
            }
        } else if self.reader == "uuid" {
            let uuid_bind = if postgres {
                &v.require_uuid
            } else {
                &v.bind_uuid
            };
            let mut bind = format!("{uuid_bind}({key})");
            if self.optional {
                bind = format!("None if {key} is None else {bind}");
            }
            bind
        } else if let Some(bind) = self.timestamp_bind(postgres) {
            let guard = if self.optional {
                format!("None if {key} is None else ")
            } else {
                String::new()
            };
            format!("{guard}_timestamp_bind_{bind}({key})")
        } else {
            key.clone()
        }
    }

    fn read(&self, v: &SqlView<'_>, row: &str, index: usize, dict: bool) -> String {
        let key = if dict {
            format!("\"{}\"", self.column)
        } else {
            index.to_string()
        };
        let reader = if self.json {
            self.ty.helper()
        } else {
            self.reader.to_owned()
        };
        let mut expr = format!("{}({row}, {key})", v.reader(&reader, dict));
        if self.enum_type {
            expr = format!("{}({expr})", self.ty.python());
        }
        if self.optional {
            expr = format!("None if {row}[{key}] is None else {expr}");
        }
        expr
    }
}

// The harness uses 120 columns. Only wrap Python expressions; SQL literal
// whitespace is significant to the generated query.
fn wrap_call(expr: &str, indent: &str, prefix: usize) -> String {
    if indent.len() + prefix + expr.len() + 1 > 120
        && let Some((function, args)) = expr.strip_suffix(')').and_then(|s| s.split_once('('))
    {
        return format!("{function}(\n{indent}    {args}\n{indent})");
    }
    expr.to_owned()
}

fn assignments(
    v: &SqlView<'_>,
    body: &mut String,
    fields: &[Column],
    row: &str,
    offset: usize,
    indent: &str,
    dict: bool,
) {
    let base = if row == "named_row" {
        12
    } else if dict {
        16
    } else {
        0
    };
    for (i, c) in fields.iter().enumerate() {
        let expr = c.read(v, row, offset + i, dict);
        let prefix = base + c.member.len() + 1;
        let wrapped = if indent.len() + prefix + expr.len() + 1 > 120
            && let Some((condition, value)) = expr
                .strip_prefix("None if ")
                .and_then(|s| s.split_once(" else "))
        {
            format!(
                "None\n{indent}if {condition}\n{indent}else {}",
                wrap_call(value, indent, base + 5)
            )
        } else {
            wrap_call(&expr, indent, prefix)
        };
        writeln!(body, "{indent}{}={wrapped},", c.member).unwrap();
    }
}

pub(super) fn factory(v: &SqlView<'_>, q: &Query) -> String {
    let class = &q.output;
    let mut out = format!(
        "def _{class}_row_factory(cursor: object, row: tuple[object, ...] | sqlite3.Row) -> {class}:\n    return {class}(\n"
    );
    assignments(v, &mut out, &q.fields, "row", 0, "        ", false);
    out.push_str("    )");
    out
}

fn result(v: &SqlView<'_>, q: &Query, postgres: bool, cur: &str) -> String {
    let class = &q.output;
    if matches!(q.kind, Kind::Update | Kind::Delete) {
        let expr = if q.rowcount {
            format!("{cur}.rowcount > 0")
        } else {
            "row is not None".into()
        };
        return match &q.bool_member {
            Some(key) => format!("return {class}(\n    {key}={expr},\n)"),
            None => format!("return {expr}"),
        };
    }
    if q.scalar {
        return format!("return {}", q.fields[0].read(v, "row", 0, false));
    }
    if q.class_row() {
        return if postgres {
            "return row".to_owned()
        } else {
            format!("return _{class}_row_factory(cursor, row)")
        };
    }
    let mut out = String::new();
    let row = if !postgres && q.dict {
        out.push_str("named_row = _as_sqlite_named_row(cursor, row)\n");
        "named_row"
    } else {
        "row"
    };
    let collections = || q.nested.iter().filter(|n| n.collection);
    for n in collections() {
        writeln!(out, "{}: list[{}] = []", n.member, n.shape).unwrap();
    }
    for n in collections() {
        writeln!(out, "for joined_row in rows:\n    if joined_row[{}] is not None:\n        {}.append(\n            {}(", n.key_index(), n.member, n.shape).unwrap();
        assignments(
            v,
            &mut out,
            &n.fields,
            "joined_row",
            n.offset,
            "                ",
            false,
        );
        out.push_str("            )\n        )\n");
    }
    writeln!(out, "return {class}(").unwrap();
    assignments(v, &mut out, &q.fields, row, 0, "    ", q.dict);
    for n in q.nested.iter().filter(|n| !n.collection) {
        let guard = if n.optional {
            format!("None\n    if row[{}] is None\n    else ", n.key_index())
        } else {
            String::new()
        };
        writeln!(out, "    {}={guard}{}(", n.member, n.shape).unwrap();
        assignments(v, &mut out, &n.fields, row, n.offset, "        ", false);
        out.push_str("    ),\n");
    }
    for n in collections() {
        writeln!(out, "    {0}={0},", n.member).unwrap();
    }
    out.push(')');
    out
}

#[derive(Template)]
#[template(path = "sql_repo/method.py.askama", escape = "none")]
struct Method<'a> {
    q: &'a Query,
    postgres: bool,
    name: String,
    service: &'a str,
    transaction: &'a str,
    arguments: String,
    cur: &'a str,
    indent: &'a str,
    factory: String,
    insert: bool,
    select: bool,
    otel: &'a Telemetry,
    result: String,
}

crate::expose!(Method<'_> {
    q, postgres, name, service, transaction, arguments, cur, indent, factory, insert, select,
    otel, result
});

pub(super) fn render(
    v: &SqlView<'_>,
    q: &Query,
    postgres: bool,
    transaction: &str,
    otel: &Telemetry,
    programs: &mut Programs,
) -> Result<String, String> {
    let cur = if postgres { "cur" } else { "cursor" };
    let factory = if postgres && q.class_row() {
        format!("class_row({})", q.output)
    } else if postgres && q.dict {
        "dict_row".into()
    } else {
        String::new()
    };
    let indent = if factory.is_empty() {
        "            "
    } else {
        "                "
    };
    let params = q
        .params
        .iter()
        .map(|c| c.bind(v, postgres))
        .collect::<Vec<_>>();
    let mut arguments = params.join(", ");
    if q.params.len() == 1 {
        arguments.push(',');
    }
    if indent.len() + 7 + arguments.len() > 120 {
        arguments.clear();
        let pad = format!("{indent}        ");
        for param in params {
            write!(arguments, "\n{pad}{},", wrap_call(&param, &pad, 0)).unwrap();
        }
        write!(arguments, "\n{indent}    ").unwrap();
    }
    let result = result(v, q, postgres, cur).replace('\n', &format!("\n{indent}"));
    let page = Method {
        q,
        postgres,
        name: v.strategy.function(&q.operation),
        service: name(v.service),
        transaction,
        arguments,
        cur,
        indent,
        factory,
        otel,
        result,
        insert: q.kind == Kind::Insert,
        select: q.kind == Kind::Select,
    };
    programs.page(v, "sql_repo/method.py.askama", &page)
}
