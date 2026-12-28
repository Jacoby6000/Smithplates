# Usage

This checkout uses the **unreleased Rust generator**. For the released
Scala plugin, use the [v0.12.1 guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
or [migrate an existing project](rust-migration.md).

## Tutorials

[Get started](getting-started.md) with a [SQLite repository](getting-started.md#sql-quickstart)
or a [FastAPI request](getting-started.md#http-quickstart). See [examples](examples.md)
for complete projects.

## Task guides

| Guide | Task |
|-------|------|
| [Install the CLI](rust-install.md) · [Run the generator](rust-run.md) | Generate from a projection or Java Smithy `run::` |
| [Embed in Rust](rust-embedding.md) | Generate files in memory |
| [SQL](sql-plugin.md) | Generate a schema and repositories, then run migrations and transactions |
| [Java JPA entities](java-jpa.md) | Generate Jakarta Persistence entities from `@sqlTable` structures |
| [HTTP](http-plugin.md) | Wire a server or client, [split output](http-plugin.md#split-http-output) and handle [WebSockets](http-plugin.md#websockets) |
| [SQL and HTTP together](integration.md) | Connect generated routes to repositories |
| [OpenAPI](openapi.md) | Export a staged projection in a [second build](../contributing/rust-openapi.md) |
| [Python model policies](python-model-policies.md) | Validate models and require nullable keys |
| [FastAPI routing](python-fastapi-routing.md) | Mount selected routes and return native responses |
| [Python client bindings](python-client-bindings.md) | Handle root JSON, multipart files, omitted fields and HTTP 204 responses |
| [Python OpenTelemetry](python-opentelemetry.md) | Trace requests and measure service and repository activity |
| [Generated Rust clients](rust-http-client.md) | Include the generated module, supply credentials and handle typed errors |
| [Custom templates](rust-custom-templates.md) | Add or replace files and [inspect a template context](rust-inspect.md) |
| [Migration and rollback](rust-migration.md) | Compare output before upgrading |

## Reference

- [Support matrix](support.md) — versions, target limits and runtime dependencies
- [Configuration](configuration.md) — [output fields and filters](configuration.md#output-entry-fields), [SQL](configuration.md#sql-settings), [HTTP](configuration.md#http-settings) and [paths](configuration.md#output-root)
- [Trait definitions](../../rust/traits/models/) · [Output deck schema](custom-templates.md#output-deck-outputsjson) · [Changelog](../../CHANGELOG.md)

## Explanation

- [Limitations](limitations.md) — migration behavior and application responsibilities
- [How the generator works](../contributing/rust-generator.md) · [Why SQL and HTTP models stay separate](integration.md#http-and-sql-model-separation)
