# Bundled target support and limits

These are **output languages**, not [platforms that run the CLI](rust-install.md#platform-support).
The preview CLI bundles every target below. A [standalone provider](rust-install.md#standalone-provider-packages)
has its own model prerequisite.

| Settings key | Generated output |
| --- | --- |
| `python.http` | [FastAPI routes and HTTPX or HTTPX2 clients](http-plugin.md) plus [WebSockets](http/websockets.md) (anonymous or bearer). |
| `typescript.http` | Async [Fetch or axios clients](typescript.md). Choose **Fetch** for [REST authentication](typescript.md#authenticate-a-fetch-request). WebSockets are anonymous only. |
| `rust.http` | [Async reqwest clients](rust-http-client.md). [Request bindings or blocking ureq](rust-http-client.md#get-payloads) for a GET subset. No WebSockets. |
| `python.sql` | Async [SQLite and PostgreSQL repositories](sql/repositories.md), schemas and [forward migrations](sql/migrations.md). |
| `java.sql` | [Jakarta Persistence 3.2 entities](java-jpa.md) and schemas. |

See [HTTP defaults and modes](configuration.md#http-settings) and
[SQL settings](configuration.md#sql-settings). Supply the application
libraries below separately.

## SQL and migrations

| Goal | Model and settings | What you supply |
| --- | --- | --- |
| Create a schema | Mark structures with `@sqlTable`. Enable `sqlite` or `postgres` and set its [migration directory](configuration.md#sql-settings). | An empty database for `v1_initial_schema.sql`. No service required for DDL. |
| Generate Java entities | Use `java.sql` with `@sqlTable`. Omit dialects for entities alone. | Java 17+, Jakarta Persistence 3.2 API and provider, a JDBC driver and persistence configuration. Java SQL doesn't generate repositories or tests. |
| Generate Python repositories | Add `@sqlService`. Without a dialect you get shared models and protocols. Enable a dialect for implementations, transactions and eligible tests. | `aiosqlite` for SQLite or `psycopg` for PostgreSQL. Implement [custom queries](sql-plugin.md#write-a-custom-query) in your application. |

### Migrations

**Don't apply a new snapshot and its incremental changes to the same
database.** They describe the same changes twice. Back up application
data before testing a migration.

| Component | Behavior and limits |
| --- | --- |
| [Initial schema](sql/migrations.md#initialize-a-database) | Regeneration replaces `v1_initial_schema.sql` with a snapshot of all projected tables, regardless of service filters. |
| [Default Python runner](https://github.com/Smithplates/smithplates-sql-python/blob/main/templates/sql_support/migrations.py.askama) | Only the initial file is in `MIGRATION_SPECS`. The runner records version and schema hash in `_smithplates_migrations`. `migrate_all()` skips unregistered files; `list_migration_files()` rejects unexpected `.sql` files. |
| [`python.sql.migrationDiff`](sql-plugin.md#forward-migrations) | Compares two projections and emits forward SQL for supported changes. It can't inspect a live database, infer the baseline generator version or execute the SQL. |
| [Ordered Python runner](sql-plugin.md#ordered-migrations) | Applies a reviewed sequence and checks history and schema drift. It can't adopt the default runner's history or undo earlier commits after a later failure. |

Start the ordered runner with an empty SQLite database or a dedicated
empty PostgreSQL schema. Preserve the original snapshot and every applied
revision.

## HTTP bindings and runtime requirements

Use `@httpService` on a versioned service with JSON serialization.
Give each operation `@http` and at least one `@tags` value. The first
tag selects its route group. A [WebSocket operation](http/websockets.md)
uses the `@http` URI and `@websocket` instead of a REST handler.

| Target | Runtime and boundaries |
| --- | --- |
| Python server | FastAPI and Pydantic 2. Implement the generated protocols and connect the [app factory and routes](python-fastapi-routing.md). Use [model policies](python-model-policies.md) to control validation. |
| Python clients | Install Pydantic 2 and either HTTPX or HTTPX2. Use the selected HTTP library consistently for client, response and exception types. [WebSocket clients](http/websockets.md) stay async even in `sync` REST mode. Use `websockets>=15` for anonymous connections and `>=17.4` for bearer credentials so cross-origin redirects strip credentials. |
| TypeScript clients | Supply Fetch or an axios instance. Both enforce the same [payload and parser limits](http/payloads.md#binary-and-streaming-payloads). Sockets need a native `WebSocket` API. |
| Rust reqwest | Include `mod.rs` in an existing crate with reqwest, Tokio, serde and serde_json. Use unique flat model names. Generation rejects recursion, timestamps, streaming, constraints such as `@length` and [other unsupported bindings](rust-http-client.md#supported-subset-and-explicit-exclusions). |
| Rust bindings and ureq | For [unauthenticated GETs](rust-http-client.md#get-payloads) with a required document or blob payload. `bindings.rs` needs only the standard library. The blocking client uses ureq and serde_json for JSON, not reqwest or Tokio. |

Select one service per Rust output entry and use distinct destinations.

Python, Fetch and [reqwest](rust-http-client.md#credentials) support
[modeled REST authentication](http-plugin.md#authentication) with bearer,
API keys or cookies. The browser manages cookies for Fetch. Use Python for
[signed requests](http/authentication.md#signed-request-payloads),
[blob uploads or streaming payloads](http/payloads.md#binary-and-streaming-payloads)
and [special client bindings](python-client-bindings.md). TypeScript rejects
blob payloads. Rust accepts [bounded GET downloads](rust-http-client.md#get-payloads).

See the [Python dependency list](../../language-test-harnesses/python/pyproject.toml),
[standalone mypy check](python-client-bindings.md#standalone-type-checking)
and [Python OpenTelemetry setup](python-opentelemetry.md).

### OpenAPI coordination

`--openapi` writes a transformed `model.json`, not an OpenAPI document.
Sibling plugins still see the original projection. Generate application
code from that projection and export the staged model in a
[second Smithy build](openapi.md).

## Generated tests

- Python [SQL integration tests](sql/repositories.md#run-the-generated-tests)
  cover one eligible table per service, not every query or composite key.
  Use a derived insert returning the single primary key and a select-one
  for the same table. Keep the root `tests/conftest.py` and install both drivers.
  PostgreSQL requires Docker with Testcontainers or a **dedicated test
  server** via `SMITHPLATES_TEST_POSTGRES_DSN`. The test role must be
  able to create and drop databases.
- HTTP golden tests compare files. Test your application logic,
  credentials and service wiring separately.

## Custom templates and files

- [Custom templates](custom-templates.md) can extend bundled output.
  A new language requires a [complete deck and `base_config.json`](configuration.md#templatedirectory-full-deck-replacement).
  External expressions use a [checked Askama subset](rust-custom-templates.md#expressions-and-control-flow),
  not arbitrary Rust. Use [static entries](template-reference.md#output-objects)
  for literal bytes.
- Replacing a deck can omit [Python SQL enum files](template-reference.md#sql-enum-side-path).
  Check [HTTP override restrictions](template-reference.md#http-templates)
  for authenticated or signed operations.
- The CLI doesn't remove stale files. [Generate into a clean directory](rust-run.md#output-and-errors)
  and publish only after success.

Ready to generate? [Choose the input your build produces](README.md).
