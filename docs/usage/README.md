# Usage

Start with the [prebuilt CLI for x86-64 Linux with glibc](rust-install.md).
Verify the archive from a trusted **Rust generator** CI run. It includes
the command and the Smithy trait definitions for the same revision.

## Tutorials

[Generate your first project](getting-started.md). Test `GET /health` in
FastAPI or insert and retrieve a widget in SQLite. For a larger example,
[explore the Python and TypeScript Petstore projects](examples.md).

## Task guides

### Add generation to a build

- [Run the CLI](rust-run.md) from Java Smithy or pass projected JSON on stdin.
- [Embed the generator in Rust](rust-embedding.md) to get files in memory.
- [Export OpenAPI](openapi.md) in a separate Smithy build.

### Model HTTP and SQL

- [Model HTTP operations](http-plugin.md) for servers, clients and WebSockets.
- [Generate SQL migrations and Python repositories](sql-plugin.md) for SQLite or PostgreSQL.
- [Generate Java JPA entities](java-jpa.md) from `@sqlTable` structures.
- [Connect routes to repositories](integration.md) without sharing API and database models.

### Use generated code

- [Mount FastAPI routes](python-fastapi-routing.md) and return native responses.
- [Set Pydantic validation policies](python-model-policies.md) for missing and nullable fields.
- [Handle Python client requests and responses](python-client-bindings.md), including uploads and HTTP 204.
- [Trace requests and time database operations](python-opentelemetry.md) with Python OpenTelemetry.
- [Add a reqwest client to a Rust crate](rust-http-client.md) and handle typed errors.

### Customize the output

- [Declare files in `outputs.json`](custom-templates.md) and add a file to a SQL project.
- [Write and override templates](rust-custom-templates.md) using the supported Askama syntax.
- [Inspect template inputs](rust-inspect.md) with `--inspect` before porting a template.

## Reference

- [Supported languages, libraries and runtime requirements](support.md)
- [Settings, service filters and output paths](configuration.md)
- [Smithy trait definitions](../../rust/traits/models/)

<a id="explanation"></a>

## What stays in your application

Keep service implementations, custom queries and application tests outside
the output directory. [Check the limits](limitations.md) of generated
migrations, tests and client bindings.

## Moving from Maven

The Scala plugin `0.12.1` uses the [historical build instructions](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage).
To switch to the unreleased Rust generator, [compare output and plan a rollback](rust-migration.md).
