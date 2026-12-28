//! Python SQL repositories. Query bindings come from table traits, including
//! tables referenced only by a derived operation or a foreign key.

mod json;
mod method;
mod query;
mod readers;
#[cfg(test)]
mod tests;
mod types;

use crate::{View, external::Programs, name, py_models::variant, sql_models::SqlView};
pub(crate) use json::union_validators;
use query::Query;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use types::{Column, Type, members};

struct Telemetry {
    traces: bool,
    metrics: bool,
}

crate::expose!(Telemetry { traces, metrics } computed { enabled: Bool });

impl Telemetry {
    fn new(v: &View<'_>) -> Self {
        let flag = |key: &str, default| {
            v.settings["sql"]["openTelemetry"][key]
                .as_bool()
                .or_else(|| v.settings["openTelemetry"][key].as_bool())
                .unwrap_or(default)
        };
        let enabled = flag("enabled", false);
        Self {
            traces: enabled && flag("traces", true),
            metrics: enabled && flag("metrics", true),
        }
    }

    fn enabled(&self) -> bool {
        self.traces || self.metrics
    }
}

#[derive(Default)]
struct Usage {
    models: BTreeSet<String>,
    enums: BTreeSet<String>,
    protocol: BTreeSet<String>,
    readers: BTreeSet<&'static str>,
    columns: BTreeSet<&'static str>,
    binds: BTreeSet<&'static str>,
    json: BTreeMap<String, Type>,
    json_columns: BTreeSet<String>,
    closure: BTreeSet<String>,
    json_symbols: BTreeSet<String>,
    datetime: bool,
    decimal: bool,
    json_timestamp: bool,
    json_epoch: bool,
    uuid: bool,
    uuid_bind: bool,
    uuid_keys: bool,
    dict: bool,
    class: bool,
}

impl Usage {
    fn reference(
        &mut self,
        v: &SqlView<'_>,
        ty: &Type,
        json: bool,
        annotated: bool,
    ) -> Result<(), String> {
        if json {
            let symbol = match ty {
                Type::Map(..) => Some("dict".into()),
                Type::List(_) => Some("list".into()),
                Type::Uuid(_) => Some(v.uuid_module.clone()),
                Type::Scalar("Unit") | Type::Model(_) | Type::Optional(_) => None,
                Type::Scalar(_) => Some(ty.python()),
            };
            self.json_symbols.extend(symbol);
        }
        match ty {
            Type::List(item) | Type::Optional(item) => self.reference(v, item, json, annotated)?,
            Type::Map(key, item) => {
                self.uuid_keys |= json && matches!(**key, Type::Uuid(_));
                self.reference(v, key, json, annotated)?;
                self.reference(v, item, json, annotated)?;
            }
            Type::Uuid(ty) => {
                self.uuid |= ty.ends_with(".UUID") || json;
                self.uuid_bind |= json;
                if annotated && !ty.ends_with(".UUID") {
                    self.models.insert(ty.clone());
                }
            }
            Type::Scalar("EpochSeconds") => {
                self.datetime = true;
                self.json_epoch = true;
            }
            Type::Scalar("Timestamp") => {
                self.datetime = true;
                self.json_timestamp |= json;
            }
            Type::Scalar("BigDecimal") => self.decimal = true,
            Type::Model(id) => {
                let shape = v.shape(id);
                let class = name(id);
                if matches!(shape["type"].as_str(), Some("enum" | "intEnum")) {
                    self.enums.insert(class.into());
                } else {
                    self.models.insert(class.into());
                    if json
                        && matches!(shape["type"].as_str(), Some("union" | "structure"))
                        && self.closure.insert(id.clone())
                    {
                        for (key, member) in members(shape) {
                            if shape["type"] == "union" {
                                self.models.insert(variant(class, key));
                            }
                            let ty = Type::json_member(v, id, member)?;
                            // Only nested model conversions cast to dict. The
                            // validator's outer parameter uses Mapping.
                            if matches!(ty.leaf(), Type::Model(inner)
                                if matches!(v.shape(inner)["type"].as_str(), Some("structure" | "union")))
                            {
                                self.json_symbols.insert("dict".into());
                            }
                            self.reference(v, &ty, true, false)?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn column(
        &mut self,
        v: &SqlView<'_>,
        c: &Column,
        postgres: bool,
        signature: bool,
    ) -> Result<(), String> {
        // Collection helpers also annotate result-only columns. Model codecs
        // construct UUIDs directly; their member annotations live in models.
        self.reference(v, &c.ty, c.json, signature || c.json)?;
        if c.json {
            self.json.insert(c.ty.sql_name(), c.ty.clone());
            // SQLite's document/model helpers delegate to the string
            // readers even when every physical key is numeric.
            if !postgres && matches!(c.ty.leaf(), Type::Model(_) | Type::Scalar("Document")) {
                self.readers.insert("str");
            }
        }
        Ok(())
    }

    fn collect(
        v: &SqlView<'_>,
        queries: &[Query],
        postgres: bool,
        sql: &crate::sql_ir::Schema,
    ) -> Result<Self, String> {
        let mut usage = Self::default();
        for q in queries {
            usage.class |= q.class_row();
            usage.dict |= q.dict;
            usage.models.extend(q.errors.iter().cloned());
            if !q.nested.is_empty() {
                usage.protocol.insert(q.output.clone());
                usage
                    .models
                    .extend(q.nested.iter().map(|n| n.shape.clone()));
            } else if !q.scalar && q.output != "bool" {
                usage.models.insert(q.output.clone());
            }
            for c in &q.params {
                usage.binds.extend(c.timestamp_bind(postgres));
                usage.uuid_bind |= c.reader == "uuid";
                usage.column(v, c, postgres, true)?;
            }
            let explicit = !(postgres && q.class_row());
            for c in q.results() {
                if explicit {
                    usage.column(v, c, postgres, q.scalar)?;
                }
                if c.json {
                    if q.dict {
                        usage.json_columns.insert(c.ty.sql_name());
                        if !postgres
                            && matches!(c.ty.leaf(), Type::Model(_) | Type::Scalar("Document"))
                        {
                            usage.columns.insert("str");
                        }
                    }
                } else if q.dict {
                    usage.columns.insert(c.reader);
                } else if explicit {
                    usage.readers.insert(c.reader);
                }
            }
        }
        if !usage.closure.is_empty() {
            crate::sql_models::validate_json_outputs(&usage.closure, &v.projections(sql)?)?;
        }
        Ok(usage)
    }

    // Only names imported into this repository can capture a codec lookup.
    // Check generated helpers too: a later def would replace an imported alias.
    fn require(&self, symbols: &[&str]) -> Result<(), String> {
        if self.uuid_bind || self.readers.contains("uuid") || self.columns.contains("uuid") {
            for &symbol in symbols {
                if self.models.contains(symbol) || self.enums.contains(symbol) {
                    return Err(format!(
                        "SQL repository model {symbol} conflicts with a generated Python binding; rename the shape"
                    ));
                }
            }
        }
        Ok(())
    }

    fn imports(
        &self,
        v: &SqlView<'_>,
        postgres: bool,
        otel: &Telemetry,
        has_sql: bool,
    ) -> Result<String, String> {
        let mut text = String::new();
        let mut local = BTreeMap::new();
        let readers = |r| self.readers.contains(r) || self.columns.contains(r);
        let row = !self.readers.is_empty() || !self.columns.is_empty() || !self.json.is_empty();
        let collections = self
            .json
            .values()
            .any(|ty| matches!(ty, Type::List(_) | Type::Map(..)));
        let import = |module: &str| -> Result<String, String> {
            self.require(&[module])?;
            Ok(format!("import {module}\n"))
        };
        let names = |symbols: &[&str]| -> Result<String, String> {
            self.require(symbols)?;
            Ok(symbols.join(", "))
        };
        self.require(&["super", "object", "isinstance"])?;
        if self.uuid_bind {
            self.require(&["TypeError"])?;
        }
        if postgres && self.binds.contains("epoch_seconds") {
            self.require(&["round", "str"])?;
        } else if !postgres || readers("uuid") || !self.json.is_empty() {
            self.require(&["str"])?;
        }
        if self.dict || collections || !self.closure.is_empty() {
            self.require(&["dict"])?;
        }
        if self.uuid_keys {
            self.require(&["ValueError"])?;
        }
        for symbol in &self.json_symbols {
            self.require(&[symbol])?;
        }
        if !self.json.is_empty()
            && (!postgres || !self.closure.is_empty() || self.json.contains_key("Document"))
        {
            text.push_str(&import("json")?);
        }
        if !postgres && row {
            text.push_str(&import("sqlite3")?);
        }
        if self.uuid || self.uuid_bind || readers("uuid") {
            let module = &v.uuid_module;
            text.push_str("import uuid");
            if module != "uuid" {
                write!(text, " as {module}").unwrap();
            }
            text.push('\n');
        }
        if self.datetime {
            let symbols = if (!postgres && readers("datetime"))
                || readers("epoch_seconds")
                || !self.binds.is_empty()
            {
                if self.enums.contains("timezone") || self.models.contains("timezone") {
                    return Err("SQL repository model shadows datetime.timezone".into());
                }
                names(&["datetime", "timezone"])?
            } else {
                names(&["datetime"])?
            };
            writeln!(text, "from datetime import {symbols}").unwrap();
        }
        if self.decimal
            || self.columns.contains("epoch_seconds")
            || postgres && (readers("epoch_seconds") || self.binds.contains("epoch_seconds"))
        {
            writeln!(text, "from decimal import {}", names(&["Decimal"])?).unwrap();
        }
        let typing = if row {
            names(&["cast", "override"])?
        } else {
            names(&["override"])?
        };
        writeln!(text, "from typing import {typing}\n").unwrap();
        if postgres {
            text.push_str(&import("psycopg")?);
            if self.class || self.dict {
                let rows = match (self.class, self.dict) {
                    (true, true) => names(&["class_row", "dict_row"])?,
                    (true, false) => names(&["class_row"])?,
                    _ => names(&["dict_row"])?,
                };
                local.insert("psycopg.rows".into(), rows);
            }
            if collections {
                local.insert("psycopg.types.json".into(), names(&["Jsonb"])?);
            }
        } else {
            text.push_str(&import("aiosqlite")?);
        }
        let package = v.package;
        let service = name(v.service);
        let module = v.strategy.member(service);
        let protocol = format!("{service}ServiceProtocol");
        self.require(&[&protocol])?;
        let block = |names: &BTreeSet<String>| {
            format!(
                "(\n    {},\n)",
                names.iter().cloned().collect::<Vec<_>>().join(",\n    ")
            )
        };
        let protocol_imports = if self.protocol.is_empty() {
            protocol
        } else {
            let mut names = self.protocol.clone();
            names.insert(protocol);
            block(&names)
        };
        local.insert(format!("{package}.{module}_protocol"), protocol_imports);
        if !self.models.is_empty() {
            local.insert(
                format!("{package}.models.{module}_models"),
                block(&self.models),
            );
        }
        for class in &self.enums {
            let module = crate::sql_models::enum_module(v, class);
            local.insert(format!("{package}.{module}"), class.clone());
        }
        if has_sql {
            if otel.enabled() {
                let root = v.settings["sql"]["rootNamespace"]
                    .as_str()
                    .unwrap_or("generated");
                let module = root
                    .split('.')
                    .filter(|s| !s.is_empty())
                    .chain(["smithplates", "codegen"])
                    .collect::<Vec<_>>()
                    .join(".");
                local.insert(module, names(&["_otel_db"])?);
            }
            let run = if postgres {
                "postgres.psycopg_transaction_run"
            } else {
                "sqlite.sqlite_transaction_run"
            };
            local.insert(format!("{package}.{run}"), names(&["run"])?);
        }
        for (module, names) in local {
            writeln!(text, "from {module} import {names}").unwrap();
        }
        Ok(text)
    }
}

pub fn render(
    v: &View<'_>,
    programs: &mut Programs,
    sql: &crate::sql_ir::Schema,
) -> Result<String, String> {
    let (postgres, implementation, connection, transaction) = match v.template {
        "sqlite/service_aiosqlite.ssp" => (
            false,
            "Aiosqlite",
            "aiosqlite.Connection",
            "aiosqlite.Connection",
        ),
        "postgres/service_psycopg.ssp" => (
            true,
            "Psycopg",
            "psycopg.AsyncConnection",
            "psycopg.AsyncTransaction",
        ),
        other => return Err(format!("unsupported SQL repository template: {other}")),
    };
    let v = &programs.sql.view(v);
    let service = name(v.service);
    let otel = Telemetry::new(v);
    let queries = query::plan(v, postgres, sql)?;
    let usage = Usage::collect(v, &queries, postgres, sql)?;
    let imports = usage.imports(v, postgres, &otel, !queries.is_empty())?;
    let mut body = format!(
        "{} Generated from {} by sql-service-codegen. Do not edit by hand.\nfrom __future__ import annotations\n\n{imports}\n\nclass {service}{implementation}Service({service}ServiceProtocol[{transaction}]):\n    def __init__(self, connection: {connection}) -> None:\n        super().__init__()\n        self._connection = connection",
        v.strategy.comment_prefix, v.service
    );
    let mut helpers = Vec::new();
    let mut factories = BTreeSet::new();
    for q in &queries {
        body.push_str("\n\n");
        body.push_str(method::render(v, q, postgres, transaction, &otel, programs)?.trim_end());
        if !postgres && q.class_row() && factories.insert(&q.output) {
            usage.require(&[&format!("_{}_row_factory", q.output)])?;
            helpers.push(method::factory(v, q));
        }
    }
    if usage.uuid_bind {
        helpers.push(readers::require_uuid(v, postgres, programs)?);
    }
    json::mappings(v, &usage, postgres, &mut helpers, programs)?;
    if !postgres && usage.dict {
        usage.require(&["_as_sqlite_named_row"])?;
        helpers.push(programs.verbatim(
            v,
            "sql_repo/named_row.py",
            include_str!("../templates/sql_repo/named_row.py"),
        )?);
    }
    for reader in &usage.readers {
        usage.require(&[&v.reader(reader, false)])?;
        helpers.push(readers::render(v, reader, postgres, false, programs)?);
    }
    for bind in &usage.binds {
        usage.require(&[&format!("_timestamp_bind_{bind}")])?;
        helpers.push(readers::timestamp(v, bind, postgres, programs)?);
    }
    json::readers(v, &usage, postgres, false, &mut helpers, programs)?;
    for reader in &usage.columns {
        usage.require(&[&v.reader(reader, true)])?;
        helpers.push(readers::render(v, reader, postgres, true, programs)?);
    }
    json::readers(v, &usage, postgres, true, &mut helpers, programs)?;
    for helper in helpers {
        body.push_str("\n\n\n");
        body.push_str(helper.trim_end());
    }
    body.push('\n');
    Ok(body)
}
