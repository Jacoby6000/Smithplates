# Usage

This checkout uses the **unreleased Rust generator**. For the released
Scala plugin, use the [v0.12.1 guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
or [migrate an existing project](rust-migration.md).

## Which guide do I open?

| I want to… | Open |
|------------|------|
| Choose a language, library or dialect | [Support matrix](support.md) · [Limitations](limitations.md) |
| Generate something on day one | [Getting started](getting-started.md) · [CLI installation](rust-install.md) |
| Pass a projected model over stdin or use Java Smithy `run::` | [Run the generator](rust-run.md) |
| Generate in memory from a Rust application | [Embed the generator](rust-embedding.md) |
| Look up a `settings.json` field or find generated files | [Configuration](configuration.md) |
| Copy a working full-stack layout | [Examples](examples.md) · [SQL and HTTP together](integration.md) |
| Extend or replace generated files | [Custom templates](rust-custom-templates.md) · [Inspect a template context](rust-inspect.md) |
| Stage a model for OpenAPI export | [OpenAPI](openapi.md) · [Two-build example](../contributing/rust-openapi.md) |
| Check changes before upgrading | [Changelog](../../CHANGELOG.md) · [Migration and rollback](rust-migration.md) |

## Feature guides

| Document | Topic |
|----------|-------|
| [SQL](sql-plugin.md) | Tables, derived queries, repository protocols, migrations and transactions |
| [HTTP](http-plugin.md) | Route groups, [nested payloads](http-plugin.md#nested-payload-bodies), authentication, errors and [WebSockets](http-plugin.md#websockets) |
| [Python model policies](python-model-policies.md) | Validation and required nullable keys |
| [FastAPI routing](python-fastapi-routing.md) | Mount selected routes and return native responses |
| [Python client bindings](python-client-bindings.md) | Root JSON, multipart files, omitted fields and alternate HTTP 204 responses |
| [Python OpenTelemetry](python-opentelemetry.md) | Trace requests and measure service and repository activity |
| [Generated Rust clients](rust-http-client.md) | Include the generated module, supply credentials and handle typed errors |

Trait definitions: [Smithy IDL](../../rust/traits/models/).
