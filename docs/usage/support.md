# Bundled target support and limits

<a id="bundled-target-support"></a>
<a id="current-language-and-framework-support"></a>

This matrix covers bundled output for the **Rust generator**,
not the [platforms that run the CLI](rust-install.md#platform-support).
The `rust` settings key selects Rust client output.

| Output | SQL | HTTP server | REST client | WebSockets |
| --- | --- | --- | --- | --- |
| Python | Async SQLite and PostgreSQL repositories | FastAPI | HTTPX (default) or HTTPX2; `async` (default), `sync` or `both` | FastAPI routes and async clients; anonymous or bearer |
| Java | [Jakarta Persistence 3.2 entities](java-jpa.md) | None | None | None |
| TypeScript | None | None | Explicit `fetch` or `axios`, async only | Native `WebSocket` client, anonymous only |
| Rust | None | None | [Async reqwest](rust-http-client.md) (default); [bindings only or blocking ureq](rust-http-client.md#get-payloads) for a GET subset | None |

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
| Python clients | Use the selected HTTPX or HTTPX2 package consistently for client, response and exception types. [WebSocket clients](http/websockets.md) stay async even in `sync` REST mode. Use `websockets>=15` for anonymous connections and `>=17.4` for bearer credentials so cross-origin redirects strip credentials. |
| TypeScript clients | Supply Fetch or an axios instance. Both enforce the same [payload and parser limits](http/payloads.md#binary-and-streaming-payloads). Sockets need a native `WebSocket` API. Neither client supports authenticated WebSockets. |
| Rust reqwest | Include `mod.rs` in an existing crate with reqwest, Tokio, serde and serde_json. Use unique flat model names. Generation rejects recursion, timestamps, streaming, constraints such as `@length` and [other unsupported bindings](rust-http-client.md#supported-subset-and-explicit-exclusions). |
| Rust bindings and ureq | For [unauthenticated GETs](rust-http-client.md#get-payloads) with a required document or blob payload. `bindings.rs` needs only the standard library. The blocking client uses ureq and serde_json for JSON, not reqwest or Tokio. |

Select one service per Rust output entry and use distinct destinations.

Python, Fetch and [reqwest](rust-http-client.md#credentials) support
[modeled REST authentication](http-plugin.md#authentication) with bearer,
API keys or cookies. Choose Fetch instead of axios for authenticated REST;
the browser manages cookies. Use Python for
[signed requests](http/authentication.md#signed-request-payloads),
[blob uploads or streaming payloads](http/payloads.md#binary-and-streaming-payloads)
and [special client bindings](python-client-bindings.md). TypeScript rejects
blob payloads. Rust accepts [bounded GET downloads](rust-http-client.md#get-payloads).

See the [Python dependency list](../../language-test-harnesses/python/pyproject.toml)
and [strict mypy checks](../contributing/rust-parity.md#python-http-typing-changes)
for Pydantic 2.13.4 and 2.14.4. Optional [Python OpenTelemetry](python-opentelemetry.md)
for SQL, FastAPI, HTTPX, HTTPX2 and WebSockets requires
`opentelemetry-api>=1.30,<2`. Applications supply providers and exporters.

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

<a id="codegen-extension-residuals"></a>

## Custom templates and files

- [Custom templates](custom-templates.md) can extend bundled output.
  A new language requires a [complete deck and `base_config.json`](configuration.md#templatedirectory-full-deck-replacement).
  External expressions use a [checked Askama subset](rust-custom-templates.md#expressions-and-control-flow),
  not arbitrary Rust or Scala. Use [static entries](template-reference.md#output-objects)
  for literal bytes.
- Replacing a deck can omit [Python SQL enum files](template-reference.md#sql-enum-side-path).
  Check [HTTP override restrictions](template-reference.md#http-templates)
  for authenticated or signed operations.
- The CLI doesn't remove stale files. [Generate into a clean directory](rust-run.md#output-and-errors)
  and publish only after success.

## Choosing a generator

- **New project:** [Install the preview](rust-install.md). Your Smithy host
  validates and projects the model. [Java Smithy](rust-run.md#run-with-java-smithy)
  sends JSON to the `smithplates` executable. The suffix in
  `run::smithplates` is a plugin alias; changing it changes the artifact
  directory. A [Rust host](rust-embedding.md) can pass JSON in memory.
  Host validation can reject a model [before generation](../contributing/rust-java.md).
- **Existing Maven build:** use the [Scala `0.12.1` guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
  or [compare outputs before switching](rust-migration.md). The preview
  doesn't load Scala SSP templates.
