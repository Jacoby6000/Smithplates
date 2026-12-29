# Bundled target support

This table covers the **Rust generator preview (`0.1.0`)**. The rows are
languages of the **generated code**, not platforms that can run the
[prebuilt CLI](rust-install.md#platform-support). For the historical Maven
plugin, use the [Scala `0.12.1` documentation](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage).

| Output | SQL | HTTP server | REST client | WebSockets |
| --- | --- | --- | --- | --- |
| Python | Async SQLite and PostgreSQL repositories | FastAPI | HTTPX (default) or HTTPX2; `async` (default), `sync` or `both` | FastAPI routes and async clients; anonymous or bearer |
| Java | [Jakarta Persistence 3.2 entities](java-jpa.md) | None | None | None |
| TypeScript | None | None | Explicit `fetch` or `axios`, async only | Native `WebSocket` client, anonymous only |
| Rust | None | None | [Async reqwest JSON subset](rust-http-client.md) | None |

## SQL and migrations

| Goal | Model and settings | What you supply |
| --- | --- | --- |
| Create a schema | Mark structures with `@sqlTable`. Enable `sqlite` or `postgres` and set its [migration directory](configuration.md#sql-settings). | An empty database for `v1_initial_schema.sql`. No service required for DDL. |
| Generate Java entities | Use `java.sql` with `@sqlTable`. Omit dialects for entities alone. | Java 17+, Jakarta Persistence 3.2 API and provider, a JDBC driver and persistence configuration. |
| Generate Python repositories | Add `@sqlService`. Without a dialect you get shared models and protocols. Enable a dialect for implementations, transactions and eligible tests. | `aiosqlite` for SQLite or `psycopg` for PostgreSQL. Implement [custom queries](sql-plugin.md) in your application. |
| Upgrade a schema | Use `python.sql.migrationDiff` for [forward SQL](sql-plugin.md#forward-migrations). The optional [ordered runner](sql-plugin.md#ordered-migrations) is a separate setting. | A previous projection, reviewed SQL and a deployment plan. The default runner applies only the initial schema. |

For generated Python integration tests, use a service with a derived
insert and select-one for the same table with one primary key. Keep the
root `tests/conftest.py` and install both drivers. For PostgreSQL use
Docker with Testcontainers or a **dedicated test server** via
`SMITHPLATES_TEST_POSTGRES_DSN`. The test role must be able to create and
drop databases. See [SQL test setup](sql-plugin.md#run-the-generated-tests).

## HTTP bindings and runtime requirements

Use `@httpService` on a versioned service with JSON serialization.
Give each operation `@http` and at least one `@tags` value. The first
tag selects its route group. A [WebSocket operation](http-plugin.md#websockets)
uses the `@http` URI and `@websocket` instead of a REST handler.

| Target | Runtime and boundaries |
| --- | --- |
| Python server | FastAPI and Pydantic 2. Implement the generated protocols and connect the [app factory and routes](python-fastapi-routing.md). Use [model policies](python-model-policies.md) to control validation. |
| Python clients | Use the selected HTTPX or HTTPX2 package consistently for client, response and exception types. [WebSocket clients](http-plugin.md#websockets) stay async even in `sync` REST mode. Use `websockets>=15` for anonymous connections and `>=17.4` for bearer credentials so cross-origin redirects strip credentials. |
| TypeScript clients | Supply Fetch or an axios instance. Sockets need a native `WebSocket` API. Choose Fetch for authenticated REST; the browser manages cookies. Neither client supports authenticated WebSockets. |
| Rust client | Include `mod.rs` in an existing crate with reqwest 0.13, Tokio and serde. Select one service per entry, with distinct destinations and unique flat model names. Check the [supported shapes and bindings](rust-http-client.md#supported-subset-and-explicit-exclusions). |

Python, Fetch and [reqwest](rust-http-client.md#credentials) support
[modeled REST authentication](http-plugin.md#authentication) with bearer,
API keys or cookies. The bundled axios client doesn't. Use Python for
[signed requests](http-plugin.md#signed-request-payloads),
[binary or streaming payloads](http-plugin.md#binary-and-streaming-payloads)
and [special client bindings](python-client-bindings.md). TypeScript and
Rust reject blob payloads.

See the [Python dependency list](../../language-test-harnesses/python/pyproject.toml)
and [strict mypy checks](../contributing/rust-parity.md#python-http-typing-changes)
for Pydantic 2.13.4 and 2.14.4. Optional [Python OpenTelemetry](python-opentelemetry.md)
for SQL, FastAPI, HTTPX, HTTPX2 and WebSockets requires
`opentelemetry-api>=1.30,<2`. Applications supply providers and exporters.

## Choosing a generator

- **New project:** [Install the preview](rust-install.md). Your Smithy host
  validates and projects the model. [Java Smithy](rust-run.md#run-with-java-smithy)
  sends JSON to the CLI; a [Rust host](rust-embedding.md) can pass it in
  memory. Host validation can reject a model [before generation](../contributing/rust-java.md).
- **Existing Maven build:** stay on the [versioned instructions](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/getting-started.md)
  or [compare outputs before switching](rust-migration.md). The preview
  doesn't load Scala SSP templates.

See [limitations](limitations.md) for behavior outside this matrix.
Custom output decks aren't bundled support for another framework.
