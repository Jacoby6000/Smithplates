# Build an application with Smithplates

- **Try checked-in code:** [Run the Petstore](../example/). You don't need the generator.
- **Generate your first project:** [Set up the preview](usage/getting-started.md),
  then [test a FastAPI route](tutorials/http.md) or [use a SQLite repository](tutorials/sqlite.md).
- **Existing project:** [Choose a target](usage/support.md),
  [add generation to your build](usage/README.md) or [fix a failed build](usage/troubleshooting.md).

## Configure generation

- [Install the CLI](usage/rust-install.md) or check the [standalone provider prerequisites](usage/rust-install.md#standalone-provider-packages).
- [Run the CLI](usage/rust-run.md) or [embed the Rust library](usage/rust-embedding.md).
- [Choose settings by language](usage/configuration.md), [filter services](usage/configuration.md#service-filter-behavior)
  and [locate the generated files](usage/configuration.md#output-root).
- [Configure Python traces and metrics](usage/python-opentelemetry.md) or
  [look up an instrument](usage/python-opentelemetry.md#instrument-catalog).

## HTTP

| I want to… | Start here |
| --- | --- |
| Turn operations into routes | [HTTP model and bindings](usage/http-plugin.md) · [FastAPI routing](usage/python-fastapi-routing.md) |
| Call a service | [Python clients](usage/http-plugin.md#generated-client-output) · [Python wire formats](usage/python-client-bindings.md) · [TypeScript Fetch or axios](usage/typescript.md) · [Rust client options](usage/rust-http-client.md) |
| Choose a transport | [Authenticated TypeScript requests](usage/typescript.md#authenticate-a-fetch-request) · [Rust GET payload limits](usage/rust-http-client.md#get-payloads) |
| Control what goes over the wire | [Authentication and signatures](usage/http/authentication.md) · [Streams and errors](usage/http/payloads.md) · [WebSockets](usage/http/websockets.md) |
| Check inputs or share an API description | [Python validation](usage/python-model-policies.md) · [OpenAPI export](usage/openapi.md) |

## Databases

- [Model tables, keys and queries](usage/sql-plugin.md), then use
  [Python repositories and transactions](usage/sql/repositories.md)
  or [Java persistence entities](usage/java-jpa.md).
- [Initialize an empty database](usage/sql/migrations.md#initialize-a-database) or
  [upgrade an existing schema](usage/sql/migrations.md#forward-migrations).
- [Connect a route to a repository](usage/integration.md).

## Customize and regenerate

- [Add a file with a template](usage/custom-templates.md) or
  [inspect the values for an existing file](usage/rust-inspect.md).
- Look up [output decks](usage/template-reference.md) and [template syntax](usage/rust-custom-templates.md).
- [Test a route change](usage/regeneration.md) or [switch from checked-in files to build-time generation](usage/rust-migration.md).

## Look something up

[Trait definitions](../rust/traits/models/) · [Changelog](../CHANGELOG.md) ·
[Contributor guide](../CONTRIBUTING.md)
