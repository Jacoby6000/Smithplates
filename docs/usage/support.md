# Bundled target support

- **Released: [v0.12.1](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage).**
  The Scala Smithy build plugin generates Python, TypeScript and Rust output.
- **Unreleased: Rust generator.** This checkout defaults to Rust and covers
  those output families plus Java entities. Build from source or use a trusted build of the
  [CLI archive](rust-install.md).

| Output language | SQL | HTTP server | HTTP client and REST modes | WebSockets |
| --- | --- | --- | --- | --- |
| Python | SQLite (`aiosqlite`) and PostgreSQL (`psycopg`), async | FastAPI | HTTPX (default) or HTTPX2; each supports `async` (default), `sync` and `both` | FastAPI routes and async clients in every REST mode; anonymous or bearer |
| Java | [Jakarta Persistence 3.2 entities](java-jpa.md) | None | None | None |
| TypeScript | None | None | Choose `fetch` or `axios` explicitly; async only | Native `WebSocket` client with either library; anonymous only |
| Rust | None | None | Async reqwest JSON client only | None |

## SQL and migrations

- **Schema:** Mark tables with `@sqlTable` and set
  [`migrationLocation`](configuration.md#sql-settings) for each enabled dialect.
  Smithplates writes the full schema to `v1_initial_schema.sql`. Generated
  runners apply only that file by default. Use `python.sql.migrationDiff`
  to [generate forward migrations](sql-plugin.md#forward-migrations) and
  the [ordered migration engine](sql-plugin.md#ordered-migrations) to run
  them and check for schema drift.
- **Repositories:** `@sqlService` produces query models and a Python protocol
  even with no dialect enabled. Enable SQLite (`aiosqlite`) or PostgreSQL
  (`psycopg`) for derived queries, transaction helpers, migration runners
  for modeled tables and integration tests for eligible operations.
  See [SQL modeling and derivation rules](sql-plugin.md).
- **Tests:** The same service needs both `@sqlDeriveInsert` and
  `@sqlDeriveSelectOne`. Keep the generated root `conftest.py`. For PostgreSQL, provide a
  dedicated `SMITHPLATES_TEST_POSTGRES_DSN` with permission to create and drop
  databases, or run Testcontainers with Docker.

## HTTP bindings and runtime requirements

Mark the service with `@httpService` and give each operation an `@http`
binding and at least one `@tags` value. Add `@websocket` for a bidirectional
endpoint. Its URI comes from `@http`; it gets separate WebSocket code and no
REST route. See [HTTP modeling](http-plugin.md) and [WebSockets](http-plugin.md#websockets).

Python HTTP models use Pydantic 2. See the [tested Python dependencies](../../language-test-harnesses/python/pyproject.toml).
The [shared validator check](../contributing/rust-parity.md#python-http-typing-changes)
covers Pydantic 2.13.4 and 2.14.4 with strict mypy and no experimental flags.

Python and TypeScript clients include a registry, route-group clients,
operation bindings and shared models. FastAPI generates the matching route
modules, service protocols and app factory. The Rust client exposes async
methods, serde models and typed errors for modeled response statuses.

| Target | What to check before choosing it |
| --- | --- |
| Python server | Supply implementations of the generated protocols. FastAPI handles routing, request validation and problem details. See [route groups and native responses](python-fastapi-routing.md) and [Pydantic model policies](python-model-policies.md). |
| Python clients | Use the selected library for transport, response and exception objects. See [root JSON, multipart, omission and alternate 204 responses](python-client-bindings.md). For WebSockets use `websockets>=15` for anonymous connections and `websockets>=17.4` when sending bearer credentials so redirects strip credentials across origins. |
| TypeScript clients | Supply Fetch or an axios instance and a native `WebSocket` API for sockets. Choose `fetch` for modeled REST authentication. Authenticated axios operations and authenticated TypeScript WebSockets are unsupported. |
| Rust client | Select one service per output entry and include `mod.rs` in an existing crate with reqwest 0.13, Tokio and serde. Flat model names must be unique. No Cargo scaffolding. Generation rejects recursion, streaming, timestamps and constraints such as `@length`. Check the [supported shapes, bindings and exclusions](rust-http-client.md#supported-subset-and-explicit-exclusions). |

[Modeled REST authentication](http-plugin.md#authentication) supports bearer,
API keys and cookies on Python and fetch; the browser manages fetch cookies.
See [Rust credentials](rust-http-client.md#credentials) for reqwest. Python
also supports [signed requests](http-plugin.md#signed-request-payloads) and
[binary and streaming payloads](http-plugin.md#binary-and-streaming-payloads).
The bundled TypeScript and Rust clients reject blob payloads.

**Python OpenTelemetry** is opt-in for SQL, FastAPI, HTTPX, HTTPX2 and
WebSockets. Traces and metrics can be enabled independently. Enabled output
requires `opentelemetry-api>=1.30,<2`; applications configure providers and
exporters. See [settings and instrument catalog](python-opentelemetry.md).

## Choosing a generator

For the **unreleased** generator, [run the CLI](rust-run.md) on a projected
Smithy 2.0 JSON model or [embed the Rust library](rust-embedding.md).
Java Smithy feeds the CLI over stdin. [OpenAPI export](../contributing/rust-openapi.md)
uses a second build. The host validates the model before generation; see
the [Java Smithy compatibility checks](../contributing/rust-java.md) for
fixtures that fail host validation.

For **v0.12.1**, use the [versioned installation guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/getting-started.md).
When [migrating](rust-migration.md), compare your generated trees and run
your application tests. External templates now use a [checked subset of
Askama](rust-custom-templates.md). Custom decks and [future work](../contributing/roadmap.md)
are outside the bundled matrix.
