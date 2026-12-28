//! Python SQL repositories. Query bindings come from table traits, including
//! tables referenced only by a derived operation or a foreign key.

mod json;
mod method;
mod query;
mod readers;
#[cfg(test)]
mod tests;
mod types;

use crate::{View, external::Programs, name, sql_models::SqlView};
pub(crate) use json::union_validators;
use query::Query;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use types::{Type, members, variant};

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
    dict: bool,
    class: bool,
}

impl Usage {
    fn reference(&mut self, v: &SqlView<'_>, ty: &Type, json: bool) -> Result<(), String> {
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
            Type::List(item) | Type::Optional(item) => self.reference(v, item, json)?,
            Type::Map(key, item) => {
                self.reference(v, key, json)?;
                self.reference(v, item, json)?;
            }
            Type::Uuid(ty) => {
                self.uuid |= ty.ends_with(".UUID") || json;
                self.uuid_bind |= json;
                if !ty.ends_with(".UUID") {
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
                            self.reference(v, &ty, true)?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn collect(v: &SqlView<'_>, queries: &[Query], postgres: bool) -> Result<Self, String> {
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
            }
            let explicit = !(postgres && q.class_row());
            for c in q.params.iter().chain(q.results().filter(|_| explicit)) {
                usage.reference(v, &c.ty, c.json)?;
                if c.json {
                    usage.json.insert(c.ty.sql_name(), c.ty.clone());
                    // SQLite's document/model helpers delegate to the string
                    // readers even when every physical key is numeric.
                    if !postgres && matches!(c.ty.leaf(), Type::Model(_) | Type::Scalar("Document"))
                    {
                        usage.readers.insert("str");
                    }
                }
            }
            for c in q.results() {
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
            crate::sql_models::validate_json_outputs(v, &usage.closure)?;
        }
        Ok(usage)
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
        if !self.json.is_empty()
            && (!postgres || !self.closure.is_empty() || self.json.contains_key("Document"))
        {
            text.push_str("import json\n");
        }
        if !postgres && row {
            text.push_str("import sqlite3\n");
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
            text.push_str("from datetime import datetime");
            if (!postgres && readers("datetime"))
                || readers("epoch_seconds")
                || !self.binds.is_empty()
            {
                if self.enums.contains("timezone") || self.models.contains("timezone") {
                    return Err("SQL repository model shadows datetime.timezone".into());
                }
                text.push_str(", timezone");
            }
            text.push('\n');
        }
        if self.decimal
            || self.columns.contains("epoch_seconds")
            || postgres && (readers("epoch_seconds") || self.binds.contains("epoch_seconds"))
        {
            text.push_str("from decimal import Decimal\n");
        }
        text.push_str(if row {
            "from typing import cast, override\n\n"
        } else {
            "from typing import override\n\n"
        });
        if postgres {
            text.push_str("import psycopg\n");
            if self.class || self.dict {
                let rows = match (self.class, self.dict) {
                    (true, true) => "class_row, dict_row",
                    (true, false) => "class_row",
                    _ => "dict_row",
                };
                local.insert("psycopg.rows".into(), rows.to_owned());
            }
            if collections {
                local.insert("psycopg.types.json".into(), "Jsonb".into());
            }
        } else {
            text.push_str("import aiosqlite\n");
        }
        let package = v.package;
        let service = name(v.service);
        let module = v.strategy.member(service);
        let protocol = format!("{service}ServiceProtocol");
        let block = |names: &BTreeSet<String>| {
            format!(
                "(\n    {},\n)",
                names.iter().cloned().collect::<Vec<_>>().join(",\n    ")
            )
        };
        let names = if self.protocol.is_empty() {
            protocol
        } else {
            let mut names = self.protocol.clone();
            names.insert(protocol);
            block(&names)
        };
        local.insert(format!("{package}.{module}_protocol"), names);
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
                local.insert(module, "_otel_db".into());
            }
            let run = if postgres {
                "postgres.psycopg_transaction_run"
            } else {
                "sqlite.sqlite_transaction_run"
            };
            local.insert(format!("{package}.{run}"), "run".into());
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
    let v = &SqlView::new(v);
    let service = name(v.service);
    let otel = Telemetry::new(v);
    let queries = query::plan(v, postgres, sql)?;
    let usage = Usage::collect(v, &queries, postgres)?;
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
            helpers.push(method::factory(v, q));
        }
    }
    if usage.uuid_bind {
        helpers.push(readers::require_uuid(v, postgres, programs)?);
    }
    json::mappings(v, &usage, postgres, &mut helpers, programs)?;
    if !postgres && usage.dict {
        helpers.push(programs.verbatim(
            v,
            "sql_repo/named_row.py",
            include_str!("../templates/sql_repo/named_row.py"),
        )?);
    }
    for reader in &usage.readers {
        helpers.push(readers::render(v, reader, postgres, false, programs)?);
    }
    for bind in &usage.binds {
        helpers.push(readers::timestamp(v, bind, postgres, programs)?);
    }
    json::readers(v, &usage, postgres, false, &mut helpers, programs)?;
    for reader in &usage.columns {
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
