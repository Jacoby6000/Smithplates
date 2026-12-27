//! Python SQL migration runners, transaction helpers, and integration tests.

use crate::{View, external::Programs};
use askama::Template;
use serde_json::Value;

mod lifecycle;
mod samples;
mod seeds;
#[cfg(test)]
mod tests;
mod uuid;

const TABLE: &str = "smithplates.codegen.sql#sqlTable";

/// Check this before copying the PostgreSQL test stub as well as rendering tests.
pub fn should_skip(v: &View<'_>) -> bool {
    match v.template {
        "sqlite/migrations_service.ssp" | "postgres/migrations_service.ssp" => {
            migration_directory(v).is_none()
                || !v.model["shapes"].as_object().is_some_and(|shapes| {
                    shapes
                        .values()
                        .any(|s| s["type"] == "structure" && !s["traits"][TABLE].is_null())
                })
        }
        "postgres/stubs/testcontainers/postgres.pyi"
        | "sqlite/tests/service_derived_sql_integration_tests.ssp"
        | "postgres/tests/service_derived_sql_integration_tests_postgres.ssp" => {
            !lifecycle::eligible(v)
        }
        _ => false,
    }
}

pub fn render(v: &View<'_>, programs: &mut Programs) -> Result<String, String> {
    if should_skip(v) {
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
            let Some(test) = lifecycle::build(v)? else {
                return Ok(String::new());
            };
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
