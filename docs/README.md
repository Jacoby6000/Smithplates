# Build an application with Smithplates

**First project:** [Set up the CLI and Java Smithy](usage/getting-started.md).
Then [test a FastAPI route](tutorials/http.md) or
[write a SQLite repository](tutorials/sqlite.md). To try a complete service
before installing anything beyond the example tools, [run the Petstore](../example/).

**Existing project:** [Add generation to your build](usage/).
If you're using the Scala plugin, [compare the two generators](usage/rust-migration.md)
before switching.

## HTTP

| I want to… | Start here |
| --- | --- |
| Turn operations into routes | [HTTP model and bindings](usage/http-plugin.md) · [FastAPI routing](usage/python-fastapi-routing.md) |
| Call a service | [Python](usage/python-client-bindings.md) · [TypeScript](usage/typescript.md) · [Rust](usage/rust-http-client.md) |
| Control what goes over the wire | [Authentication and signatures](usage/http/authentication.md) · [Streams and errors](usage/http/payloads.md) · [WebSockets](usage/http/websockets.md) |
| Check inputs or share an API description | [Python validation](usage/python-model-policies.md) · [OpenAPI export](usage/openapi.md) |

## Databases

- [Model tables, keys and queries](usage/sql-plugin.md), then use
  [Python repositories and transactions](usage/sql/repositories.md)
  or [Java persistence entities](usage/java-jpa.md).
- [Create a schema and migrate it](usage/sql/migrations.md).
- [Connect a route to a repository](usage/integration.md) and
  [trace HTTP and SQL calls](usage/python-opentelemetry.md).

## Change generated code

- [Add a file with a template](usage/custom-templates.md) or
  [inspect the values for an existing file](usage/rust-inspect.md).
- [Regenerate safely](usage/regeneration.md) and
  [diagnose a failed build](usage/troubleshooting.md).

## Look something up

[Supported targets and limits](usage/support.md) ·
[Settings](usage/configuration.md) · [CLI](usage/rust-run.md) ·
[Template syntax](usage/rust-custom-templates.md) ·
[Trait definitions](../rust/traits/models/) · [Changelog](../CHANGELOG.md)

Changing the generator itself? [Start with the contributor guide](../CONTRIBUTING.md).
