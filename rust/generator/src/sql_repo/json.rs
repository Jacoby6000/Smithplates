use super::{
    Usage,
    readers::row_args,
    types::{Type, members},
    variant,
};
use crate::{View, external::Programs, name, sql_models::SqlView};
use askama::Template;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq)]
enum Conversion {
    Dump,
    Read,
    Validate,
}

impl Conversion {
    fn mapper(self, v: &View<'_>, id: &str) -> String {
        let class = name(id);
        if self == Self::Validate && v.shape(id)["type"] == "union" {
            let suffix = v.strategy.member(class);
            format!("validate_{}", suffix.strip_suffix('_').unwrap_or(&suffix))
        } else {
            format!("_map_to_{class}")
        }
    }
}

fn expression(v: &SqlView<'_>, ty: &Type, value: &str, conversion: Conversion) -> String {
    let dump = conversion == Conversion::Dump;
    let local = |variable: &str| {
        if matches!(ty.leaf(), Type::Model(id) if name(id) == variable) {
            format!("{variable}_")
        } else {
            variable.to_owned()
        }
    };
    match ty {
        Type::Uuid(_) if dump => format!("str({}({value}))", v.require_uuid),
        Type::Uuid(_) => format!("{}.UUID(cast(str, {value}))", v.uuid_module),
        Type::Optional(inner) => {
            let item = expression(v, inner, value, conversion);
            format!("({item} if {value} is not None else None)")
        }
        Type::List(inner) => {
            let var = local("item");
            let item = expression(v, inner, &var, conversion);
            if dump {
                format!("[{item} for {var} in {value}]")
            } else {
                format!("[{item} for {var} in cast(list[object], {value})]")
            }
        }
        Type::Map(key_type, inner) => {
            let key = local("key");
            let var = local("mapped_value");
            let item = expression(v, inner, &var, conversion);
            if dump {
                let encoded = expression(v, key_type, &key, conversion);
                format!("{{{encoded}: {item} for {key}, {var} in {value}.items()}}")
            } else {
                let data = format!("cast(dict[str, object], {value})");
                let (decoded, data) = if matches!(**key_type, Type::Uuid(_)) {
                    (key.clone(), format!("{}({data})", v.uuid_keys))
                } else {
                    (format!("str({key})"), data)
                };
                format!("{{{decoded}: {item} for {key}, {var} in {data}.items()}}")
            }
        }
        Type::Model(id) => {
            let class = name(id);
            match (v.shape(id)["type"].as_str(), dump) {
                (Some("structure" | "union"), true) => format!("_dump_{class}({value})"),
                (Some("structure" | "union"), false) => {
                    let mapper = conversion.mapper(v, id);
                    format!("{mapper}(cast(dict[str, object], {value}))")
                }
                (Some("enum" | "intEnum"), true) => format!("{value}.value"),
                (Some("enum" | "intEnum"), false) => format!("{class}({value})"),
                (_, false) => format!("cast({class}, {value})"),
                (_, true) => value.to_owned(),
            }
        }
        Type::Scalar(s) => match (*s, dump) {
            ("Unit", true) => "{}".into(),
            ("Unit", false) => "None".into(),
            ("EpochSeconds", true) => format!("_json_dump_epoch_seconds({value})"),
            ("EpochSeconds", false) => format!("_map_json_epoch_seconds({value})"),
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
    mapper: String,
    parameter: String,
    discriminator: String,
    validate: bool,
    union: bool,
    keys: String,
    fields: Vec<Member<'a>>,
}

crate::expose!(Model<'_> { class, mapper, parameter, discriminator, validate, union, keys, fields });
crate::expose!(Member<'_> { key, variant, map, dump });

fn mapper(
    v: &SqlView<'_>,
    id: &str,
    read: Conversion,
    programs: &mut Programs,
) -> Result<String, String> {
    let shape = v.shape(id);
    let class = name(id);
    let union = shape["type"] == "union";
    let typed = members(shape)
        .map(|(key, member)| Ok((key, member, Type::json_member(v, id, member)?)))
        .collect::<Result<Vec<_>, String>>()?;
    // Union aliases appear only in annotations. Structure constructors and
    // payload types used in casts or enum conversions need a global lookup.
    let local = |base: &str| {
        let mut symbol = base.to_owned();
        while (!union && symbol == class)
            || typed.iter().any(|(_, _, ty)| {
                matches!(ty.leaf(), Type::Model(target) if name(target) == symbol
                    && !matches!(v.shape(target)["type"].as_str(), Some("structure" | "union")))
            })
        {
            symbol.push('_');
        }
        symbol
    };
    let parameter = local("data");
    let discriminator = local("present");
    let mut fields = Vec::new();
    for (key, member, ty) in typed {
        let convert = |value: String, conversion| {
            let expr = expression(v, &ty, &value, conversion);
            let indent = if union { 12 } else { 8 };
            let prefix = key.len() + if conversion == Conversion::Dump { 5 } else { 2 };
            if !crate::sql_models::member_optional(shape, member) {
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
            map: convert(format!("{parameter}[\"{key}\"]"), read),
            dump: convert(format!("value.{key}"), Conversion::Dump),
        });
    }
    let keys = fields
        .iter()
        .map(|m| format!("\"{}\"", m.key))
        .collect::<Vec<_>>()
        .join(", ");
    let page = Model {
        class,
        mapper: read.mapper(v, id),
        parameter,
        discriminator,
        validate: read == Conversion::Validate,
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

/// Model modules need only the read side of the union's transitive JSON codecs.
pub(crate) fn union_validators(
    v: &SqlView<'_>,
    models: &[&str],
    mut exports: BTreeSet<String>,
    projections: &crate::sql_models::Projections<'_>,
    programs: &mut Programs,
) -> Result<Vec<String>, String> {
    let mut usage = Usage::default();
    for &id in models {
        if v.shape(id)["type"] == "union" {
            usage.reference(v, &Type::Model(id.to_owned()), true, false)?;
        }
    }
    crate::sql_models::validate_json_outputs(&usage.closure, projections)?;
    for id in &usage.closure {
        let mapper = Conversion::Validate.mapper(v, id);
        if !exports.insert(mapper.clone()) {
            return Err(format!("duplicate SQL union validator {mapper}"));
        }
    }
    // Aliases and enum imports can shadow the decorator at import time
    // as well as names the mappers resolve at call time.
    let mut dependencies = vec![
        "dataclass",
        "_Mapping",
        "cast",
        "ValueError",
        "len",
        "sorted",
        "object",
        "str",
    ];
    dependencies.extend(usage.json_symbols.iter().map(String::as_str));
    if usage.uuid_keys {
        dependencies.push(&v.uuid_keys);
    }
    if usage.datetime {
        dependencies.extend(["datetime", "isinstance"]);
    }
    if usage.json_timestamp {
        dependencies.push("_map_json_timestamp");
    }
    if usage.json_epoch {
        dependencies.extend(["_map_json_epoch_seconds", "int"]);
    }
    for dependency in dependencies {
        if exports.contains(dependency) {
            return Err(format!(
                "SQL model shadows union validator dependency {dependency}"
            ));
        }
    }
    let mut helpers = Vec::new();
    model_mappings(v, &usage, Conversion::Validate, &mut helpers, programs)?;
    Ok(helpers)
}

#[derive(Template)]
#[template(path = "sql_repo/uuid_keys.py.askama", escape = "none")]
struct UuidKeys<'a> {
    function: &'a str,
    module: &'a str,
}

crate::expose!(UuidKeys<'_> { function, module });

fn model_mappings(
    v: &SqlView<'_>,
    usage: &Usage,
    read: Conversion,
    helpers: &mut Vec<String>,
    programs: &mut Programs,
) -> Result<(), String> {
    if usage.uuid_keys {
        helpers.push(programs.page(
            v,
            "sql_repo/uuid_keys.py.askama",
            &UuidKeys {
                function: &v.uuid_keys,
                module: &v.uuid_module,
            },
        )?);
    }
    if usage.json_epoch {
        helpers.push(programs.verbatim(
            v,
            "sql_repo/json_epoch_seconds.py",
            include_str!("../../templates/sql_repo/json_epoch_seconds.py"),
        )?);
        if read == Conversion::Read {
            // Reserve _dump_<shape> for the generated structure and union dumpers.
            if usage.models.contains("_json_dump_epoch_seconds")
                || usage.enums.contains("_json_dump_epoch_seconds")
            {
                return Err("SQL repository model shadows _json_dump_epoch_seconds".into());
            }
            helpers.push(programs.verbatim(
                v,
                "sql_repo/dump_json_epoch_seconds.py",
                include_str!("../../templates/sql_repo/dump_json_epoch_seconds.py"),
            )?);
        }
    }
    if usage.json_timestamp {
        helpers.push(programs.verbatim(
            v,
            "sql_repo/json_timestamp.py",
            include_str!("../../templates/sql_repo/json_timestamp.py"),
        )?);
        if read == Conversion::Read {
            helpers.push(programs.verbatim(
                v,
                "sql_repo/dump_json_timestamp.py",
                include_str!("../../templates/sql_repo/dump_json_timestamp.py"),
            )?);
        }
    }
    let mut ids = usage.closure.iter().collect::<Vec<_>>();
    ids.sort_by_key(|id| (v.shape(id)["type"] == "union", name(id)));
    for id in ids {
        helpers.push(mapper(v, id, read, programs)?);
    }
    Ok(())
}

pub(super) fn mappings(
    v: &SqlView<'_>,
    usage: &Usage,
    postgres: bool,
    helpers: &mut Vec<String>,
    programs: &mut Programs,
) -> Result<(), String> {
    for id in &usage.closure {
        usage.require(&[
            &Conversion::Read.mapper(v, id),
            &format!("_dump_{}", name(id)),
        ])?;
    }
    if usage.json_epoch {
        usage.require(&["_map_json_epoch_seconds"])?;
    }
    if usage.json_timestamp {
        usage.require(&["_map_json_timestamp", "_dump_json_timestamp"])?;
    }
    model_mappings(v, usage, Conversion::Read, helpers, programs)?;
    for ty in usage
        .json
        .values()
        .filter(|t| matches!(t, Type::List(_) | Type::Map(..)))
    {
        let helper = ty.helper();
        let bind = format!("_json_bind_{helper}");
        let read = format!("_read_{helper}");
        let column = format!("{read}_col");
        usage.require(&[&bind, &read, &column])?;
        let annotation = ty.python();
        let (encoder, returns) = if postgres {
            ("Jsonb", "Jsonb | None")
        } else {
            ("json.dumps", "str | None")
        };
        let dumped = expression(v, ty, "value", Conversion::Dump);
        let mut dump = format!("{encoder}({dumped})");
        if dump.len() + 11 > 120 {
            dump = format!(
                "{encoder}(\n        {}\n    )",
                comprehension(&dumped, 8, 0)
            );
        }
        let page = Collection {
            bind_signature: signature(&bind, &format!("value: {annotation} | None"), returns, true),
            read_signature: signature(&read, row_args(postgres, false), &annotation, false),
            column_signature: signature(&column, row_args(postgres, true), &annotation, false),
            postgres,
            dump,
            map: comprehension(&expression(v, ty, "data", Conversion::Read), 4, 7),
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
        let suffix = if named { "_col" } else { "" };
        usage.require(&[&format!("_read_{helper}{suffix}")])?;
        if !named {
            usage.require(&[&format!("_json_bind_{helper}")])?;
        }
        let page = Reader {
            helper: &helper,
            class,
            document: kind == 2,
            postgres,
            named,
            args: row_args(postgres, named),
            key: if named { "column" } else { "index" },
            suffix,
        };
        helpers.push(programs.page(v, "sql_repo/json_reader.py.askama", &page)?);
    }
    Ok(())
}
