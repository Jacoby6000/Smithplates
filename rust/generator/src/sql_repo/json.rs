use super::{
    Usage,
    readers::row_args,
    types::{Type, members, required, variant},
};
use crate::{View, external::Programs, name};
use askama::Template;
use std::collections::BTreeSet;

fn expression(v: &View<'_>, ty: &Type, value: &str, dump: bool) -> String {
    match ty {
        Type::Uuid(_) if dump => format!("str(_require_uuid({value}))"),
        Type::Uuid(_) => format!(
            "{}.UUID(cast(str, {value}))",
            crate::sql_models::uuid_module(v)
        ),
        Type::Nullable(inner) => {
            let item = expression(v, inner, value, dump);
            format!("({item} if {value} is not None else None)")
        }
        Type::List(inner) => {
            let item = expression(v, inner, "item", dump);
            if dump {
                format!("[{item} for item in {value}]")
            } else {
                format!("[{item} for item in cast(list[object], {value})]")
            }
        }
        Type::Map(inner) => {
            let item = expression(v, inner, "mapped_value", dump);
            if dump {
                format!("{{key: {item} for key, mapped_value in {value}.items()}}")
            } else {
                format!(
                    "{{str(key): {item} for key, mapped_value in cast(dict[str, object], {value}).items()}}"
                )
            }
        }
        Type::Model(id) => {
            let class = name(id);
            match (v.shape(id)["type"].as_str(), dump) {
                (Some("structure" | "union"), true) => format!("_dump_{class}({value})"),
                (Some("structure" | "union"), false) => {
                    format!("_map_to_{class}(cast(dict[str, object], {value}))")
                }
                (Some("enum" | "intEnum"), true) => format!("{value}.value"),
                (Some("enum" | "intEnum"), false) => format!("{class}({value})"),
                (_, false) => format!("cast({class}, {value})"),
                (_, true) => value.to_owned(),
            }
        }
        Type::Scalar(s) => match (*s, dump) {
            ("Timestamp", true) => format!("_dump_json_timestamp({value})"),
            ("Timestamp", false) => format!("_map_json_timestamp({value})"),
            ("Blob", true) => format!("{value}.hex()"),
            ("Blob", false) => format!("bytes.fromhex(cast(str, {value}))"),
            ("BigDecimal", true) => format!("str({value})"),
            ("BigDecimal", false) => format!("Decimal(str({value}))"),
            ("Document", _) | (_, true) => value.to_owned(),
            _ => format!("cast({}, {value})", ty.python()),
        },
    }
}

// Wrap comprehensions recursively, keeping the outer `for` beside its
// expression whenever the contents fit on the continuation line.
fn comprehension(expr: &str, indent: usize, prefix: usize) -> String {
    if indent + prefix + expr.len() <= 120 || !(expr.starts_with('{') || expr.starts_with('[')) {
        return expr.to_owned();
    }
    let inner = &expr[1..expr.len() - 1];
    let spaces = " ".repeat(indent);
    let content = if inner.len() + indent + 4 > 120
        && let Some((item, clause)) = inner.rsplit_once(" for ")
    {
        let (key, value) = item
            .split_once(": ")
            .map_or(("", item), |(key, value)| (&item[..key.len() + 2], value));
        let value = comprehension(value, indent + 4, key.len());
        format!("{key}{value}\n{spaces}    for {clause}")
    } else {
        inner.to_owned()
    };
    format!(
        "{}\n{spaces}    {content}\n{spaces}{}",
        &expr[..1],
        &expr[expr.len() - 1..]
    )
}

struct Member<'a> {
    key: &'a str,
    variant: String,
    map: String,
    dump: String,
}

#[derive(Template)]
#[template(path = "sql_repo/json_model.py.askama", escape = "none")]
struct Model<'a> {
    class: &'a str,
    union: bool,
    keys: String,
    fields: Vec<Member<'a>>,
}

crate::expose!(Model<'_> { class, union, keys, fields });
crate::expose!(Member<'_> { key, variant, map, dump });

fn mapper(v: &View<'_>, id: &str, programs: &mut Programs) -> Result<String, String> {
    let shape = v.shape(id);
    let class = name(id);
    let union = shape["type"] == "union";
    let mut fields = Vec::new();
    for (key, member) in members(shape) {
        let ty = Type::member(v, member)?;
        let convert = |value: String, dump| {
            let expr = expression(v, &ty, &value, dump);
            let indent = if union { 12 } else { 8 };
            let prefix = key.len() + if dump { 5 } else { 2 };
            if union || required(member) {
                return comprehension(&expr, indent, prefix);
            }
            let single = format!("({expr} if {value} is not None else None)");
            if single.len() + prefix + indent <= 120 {
                return single;
            }
            if single.len() + indent + 2 <= 120 {
                return format!("(\n            {}\n        )", &single[1..single.len() - 1]);
            }
            let inner = comprehension(&expr, indent + 4, 0);
            format!(
                "(\n            {inner}\n            if {value} is not None\n            else None\n        )"
            )
        };
        fields.push(Member {
            key,
            variant: variant(class, key),
            map: convert(format!("data[\"{key}\"]"), false),
            dump: convert(format!("value.{key}"), true),
        });
    }
    let keys = fields
        .iter()
        .map(|m| format!("\"{}\"", m.key))
        .collect::<Vec<_>>()
        .join(", ");
    let page = Model {
        class,
        union,
        keys,
        fields,
    };
    programs.page(v, "sql_repo/json_model.py.askama", &page)
}

#[derive(Template)]
#[template(path = "sql_repo/json_collection.py.askama", escape = "none")]
struct Collection {
    bind_signature: String,
    read_signature: String,
    column_signature: String,
    postgres: bool,
    dump: String,
    map: String,
}

crate::expose!(Collection {
    bind_signature,
    read_signature,
    column_signature,
    postgres,
    dump,
    map
});

fn signature(function: &str, args: &str, result: &str, single: bool) -> String {
    let line = format!("def {function}({args}) -> {result}:");
    if line.len() <= 120 {
        return line;
    }
    let comma = if single { "," } else { "" };
    format!("def {function}(\n    {args}{comma}\n) -> {result}:")
}

pub(super) fn mappings(
    v: &View<'_>,
    usage: &Usage,
    postgres: bool,
    helpers: &mut Vec<String>,
    programs: &mut Programs,
) -> Result<(), String> {
    if usage.json_timestamp {
        helpers.push(programs.verbatim(
            v,
            "sql_repo/json_timestamp.py",
            include_str!("../../templates/sql_repo/json_timestamp.py"),
        )?);
    }
    let mut ids = usage.closure.iter().collect::<Vec<_>>();
    ids.sort_by_key(|id| (v.shape(id)["type"] == "union", name(id)));
    for id in ids {
        helpers.push(mapper(v, id, programs)?);
    }
    for ty in usage
        .json
        .values()
        .filter(|t| matches!(t, Type::List(_) | Type::Map(_)))
    {
        let helper = ty.helper();
        let annotation = ty.python();
        let (encoder, returns) = if postgres {
            ("Jsonb", "Jsonb | None")
        } else {
            ("json.dumps", "str | None")
        };
        let dumped = expression(v, ty, "value", true);
        let mut dump = format!("{encoder}({dumped})");
        if dump.len() + 11 > 120 {
            dump = format!(
                "{encoder}(\n        {}\n    )",
                comprehension(&dumped, 8, 0)
            );
        }
        let page = Collection {
            bind_signature: signature(
                &format!("_json_bind_{helper}"),
                &format!("value: {annotation} | None"),
                returns,
                true,
            ),
            read_signature: signature(
                &format!("_read_{helper}"),
                row_args(postgres, false),
                &annotation,
                false,
            ),
            column_signature: signature(
                &format!("_read_{helper}_col"),
                row_args(postgres, true),
                &annotation,
                false,
            ),
            postgres,
            dump,
            map: comprehension(&expression(v, ty, "data", false), 4, 7),
        };
        helpers.push(programs.page(v, "sql_repo/json_collection.py.askama", &page)?);
    }
    Ok(())
}

#[derive(Template)]
#[template(path = "sql_repo/json_reader.py.askama", escape = "none")]
struct Reader<'a> {
    helper: &'a str,
    class: &'a str,
    document: bool,
    postgres: bool,
    named: bool,
    args: &'a str,
    key: &'a str,
    suffix: &'a str,
}

crate::expose!(Reader<'_> { helper, class, document, postgres, named, args, key, suffix });

pub(super) fn readers(
    v: &View<'_>,
    usage: &Usage,
    postgres: bool,
    named: bool,
    helpers: &mut Vec<String>,
    programs: &mut Programs,
) -> Result<(), String> {
    let mut types = BTreeSet::new();
    for (sql, ty) in &usage.json {
        if named && !usage.json_columns.contains(sql) {
            continue;
        }
        match ty.leaf() {
            Type::Model(id) if usage.closure.contains(id) => {
                types.insert((
                    if v.shape(id)["type"] == "union" { 0 } else { 1 },
                    name(id),
                    ty.leaf().helper(),
                ));
            }
            Type::Scalar("Document") if sql == "Document" => {
                types.insert((2, "Document", ty.helper()));
            }
            _ => {}
        }
    }
    for (kind, class, helper) in types {
        let page = Reader {
            helper: &helper,
            class,
            document: kind == 2,
            postgres,
            named,
            args: row_args(postgres, named),
            key: if named { "column" } else { "index" },
            suffix: if named { "_col" } else { "" },
        };
        helpers.push(programs.page(v, "sql_repo/json_reader.py.askama", &page)?);
    }
    Ok(())
}
