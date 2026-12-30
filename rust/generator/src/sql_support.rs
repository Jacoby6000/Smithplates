//! Python SQL migration runners, transaction helpers, and integration tests.

use crate::{View, external::Programs};
use askama::Template;
use serde_json::Value;
use std::collections::{HashMap, hash_map::Entry};

mod lifecycle;
mod samples;
mod seeds;
#[cfg(test)]
mod tests;
mod uuid;

const TABLE: &str = "smithplates.codegen.sql#sqlTable";

/// One SQL output and naming strategy. The selected operations also determine
/// UUID aliases and which timestamp samples use epoch seconds.
pub(crate) struct Cache<'a> {
    shapes: &'a Value,
    services: HashMap<String, Selection<'a>>,
}

struct Selection<'a> {
    operations: Vec<String>,
    plan: Option<lifecycle::Plan<'a>>,
}

impl<'a> Cache<'a> {
    pub(crate) fn new(model: &'a Value) -> Self {
        Self {
            shapes: &model["shapes"],
            services: HashMap::new(),
        }
    }

    fn plan(
        &mut self,
        v: &crate::sql_models::SqlView<'_>,
    ) -> Result<Option<&lifecycle::Plan<'a>>, String> {
        let selection = match self.services.entry(v.service.to_owned()) {
            Entry::Occupied(slot) if slot.get().operations == v.operations => slot.into_mut(),
            slot => slot
                .insert_entry(Selection {
                    operations: v.operations.to_vec(),
                    plan: lifecycle::build(v, self.shapes)?,
                })
                .into_mut(),
        };
        Ok(selection.plan.as_ref())
    }
}

pub(crate) fn should_skip(v: &View<'_>, cache: &Cache<'_>) -> bool {
    match v.template {
        "sqlite/migrations_service.ssp" | "postgres/migrations_service.ssp" => {
            migration_directory(v).is_none()
                || !v.model["shapes"].as_object().is_some_and(|shapes| {
                    shapes
                        .values()
                        .any(|s| s["type"] == "structure" && !s["traits"][TABLE].is_null())
                })
        }
        // Overrides can leave the copied stub without a bundled test. Checking
        // eligibility alone must never trigger sample or seed diagnostics.
        "postgres/stubs/testcontainers/postgres.pyi" => cache
            .services
            .get(v.service)
            .filter(|s| s.operations == v.operations)
            .map_or_else(|| !lifecycle::eligible(v), |s| s.plan.is_none()),
        _ => false,
    }
}

pub(crate) fn render(
    v: &View<'_>,
    cache: &mut Cache<'_>,
    programs: &mut Programs,
) -> Result<String, String> {
    if should_skip(v, cache) {
        return Ok(String::new());
    }
    let body = match v.template {
        "sqlite/sqlite_transaction_run.ssp" => {
            let page = SqliteTransaction {
                otel: telemetry(v.settings),
            };
            programs.page(v, "sql_support/sqlite_transaction.py.askama", &page)
        }
        "postgres/psycopg_transaction_run.ssp" => {
            let page = PostgresTransaction {
                otel: telemetry(v.settings),
            };
            programs.page(v, "sql_support/postgres_transaction.py.askama", &page)
        }
        "sqlite/migrations_service.ssp" | "postgres/migrations_service.ssp" => {
            let page = Migration {
                service: v.service,
                postgres: v.variant == "postgres",
            };
            programs.page(v, "sql_support/migrations.py.askama", &page)
        }
        "sqlite/tests/service_derived_sql_integration_tests.ssp"
        | "postgres/tests/service_derived_sql_integration_tests_postgres.ssp" => {
            let v = &programs.sql.view(v);
            let sql = &v.settings["sql"];
            let single;
            let plan = if sql["sqlite"]["enable"] == true && sql["postgres"]["enable"] == true {
                cache.plan(v)?
            } else {
                single = lifecycle::build(v, cache.shapes)?;
                single.as_ref()
            };
            let Some(plan) = plan else {
                return Ok(String::new());
            };
            let test = plan.integration(v)?;
            programs.page(v, "sql_support/integration.py.askama", &test)
        }
        _ => return Err(format!("unsupported SQL support template: {}", v.template)),
    }?;
    Ok(format!("{}\n", body.trim_end()))
}

fn migration_directory<'a>(v: &'a View<'_>) -> Option<&'a str> {
    v.settings["sql"][v.variant]["migrationLocation"].as_str()
}

#[derive(Template)]
#[template(path = "sql_support/migrations.py.askama", escape = "none")]
struct Migration<'a> {
    service: &'a str,
    postgres: bool,
}

#[derive(Template)]
#[template(path = "sql_support/sqlite_transaction.py.askama", escape = "none")]
struct SqliteTransaction {
    otel: Telemetry,
}

#[derive(Template)]
#[template(path = "sql_support/postgres_transaction.py.askama", escape = "none")]
struct PostgresTransaction {
    otel: Telemetry,
}

struct Telemetry {
    enabled: bool,
    module: String,
    traces: &'static str,
    metrics: &'static str,
}

crate::expose!(Migration<'_> { service, postgres });
crate::expose!(SqliteTransaction { otel });
crate::expose!(PostgresTransaction { otel });
crate::expose!(Telemetry {
    enabled,
    module,
    traces,
    metrics
});

fn telemetry(settings: &Value) -> Telemetry {
    let sql = &settings["sql"];
    let flag = |key: &str, default| {
        sql["openTelemetry"][key]
            .as_bool()
            .or_else(|| settings["openTelemetry"][key].as_bool())
            .unwrap_or(default)
    };
    let traces = flag("traces", true);
    let metrics = flag("metrics", true);
    let module = sql["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split('.')
        .filter(|s| !s.is_empty())
        .chain(["smithplates", "codegen"])
        .collect::<Vec<_>>()
        .join(".");
    Telemetry {
        enabled: flag("enabled", false) && (traces || metrics),
        module,
        traces: if traces { "True" } else { "False" },
        metrics: if metrics { "True" } else { "False" },
    }
}
