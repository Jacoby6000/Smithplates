# OpenAPI

Generate application code from the original model. For OpenAPI, use the
[Rust CLI](rust-install.md) to stage a copy of the HTTP projection, then
export the staged model in a separate Smithy build. Other plugins in the
first build still receive the original projection.

## Projection transforms

With a projected Smithy 2.0 JSON AST and mixins flattened, run:

```sh
smithplates --openapi --output stage < api-model.json
```

Alternatively, use Java Smithy's [`run` plugin](rust-run.md#run-with-java-smithy).
With your API in `model/api/` and the archive's models copied to `traits/`,
save this as `stage.json`:

```json
{
  "version": "1.0",
  "sources": ["model/api"],
  "imports": ["traits"],
  "projections": {
    "stage": {
      "transforms": [{ "name": "flattenAndRemoveMixins" }],
      "plugins": {
        "run::project": { "command": ["./tools/smithplates", "--openapi"] }
      }
    }
  }
}
```

```sh
smithy build -c stage.json --projection stage --output build/first
```

Use `build/first/stage/project/model.json` from this build, or
`stage/model.json` from the direct command. Both add missing `@httpError`
values from `@httpProblem(code: ...)` and missing `@restJson1` on
`@httpService` services. They then strip selected HTTP codegen traits,
including `@httpService`, `@httpProblem` and `@httpStaticHeader`.
`@websocket` and `@httpCookieAuth` remain. Filter operations before staging
if you want to exclude them from the export.

## Build-classpath dependencies

Save this as `export.json`. Set `service` to your API's shape ID. These
dependency versions match Java Smithy CLI 1.71.0.

```json
{
  "version": "1.0",
  "maven": {
    "dependencies": [
      "software.amazon.smithy:smithy-aws-traits:1.71.0",
      "software.amazon.smithy:smithy-openapi:1.71.0"
    ]
  },
  "plugins": {
    "openapi": {
      "service": "example.api#ExampleService",
      "protocol": "aws.protocols#restJson1"
    }
  }
}
```

After staging succeeds, pass only the transformed file to the second build.
Reimporting the original sources would restore the stripped traits.

```sh
smithy build -c export.json --plugin openapi --output build/second \
  build/first/stage/project/model.json
```

Find the document under `build/second/source/openapi/`. See the
[two-build Petstore example](../contributing/rust-openapi.md) for a complete
export and comparison. For older builds, see the [v0.12.1 transforms](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/openapi.md)
and the [migration guide](rust-migration.md).

## Coordinating with generated code

When combining Smithplates and OpenAPI Generator:

- Use Smithplates for FastAPI server wiring and service protocol boundaries.
- Use OpenAPI Generator for clients or for model/client artifacts your application still needs.
- Keep OpenAPI projections scoped to HTTP API Smithy files, not SQL database model files.
- Keep generated package names aligned when application code imports both generated trees.

The [Python petstore example](../../example/python/) uses Smithplates for FastAPI server wiring, SQL repositories, and a Smithplates httpx client from the same `@httpService` model. It also exports OpenAPI and regenerates a comparison client with OpenAPI Generator under [`example/openapi-reference-python/`](../../example/openapi-reference-python/). Prefer the Smithplates client for in-tree tests; use the OpenAPI Generator client when comparing against external-consumer workflows.

## Source separation

OpenAPI projections should target API Smithy files and the API service shape. Do not include SQL Smithy files in OpenAPI projections. SQL traits are persistence concerns and should not leak into the wire contract.
