# Petstore Smithy model

Language-neutral Smithy sources for the petstore reference implementation. Directory
layout mirrors namespace layout: `petstore.api` under `petstore/api/`, `petstore.db`
under `petstore/db/`.

The [Python server and client](../python/) and [TypeScript client](../typescript/)
use `petstore/` as their Smithy source. The [OpenAPI reference client](../openapi-reference-python/)
uses `petstore/api/` for a separate export.

## Regenerate the petstore examples

From the repository root, with the [example tools](../../CONTRIBUTING.md#tools-by-target):

```bash
./scripts/run-example-build.sh all
```

The script uses Java Smithy CLI 1.71.0 (`SMITHY_BIN`, `smithy` on `PATH`,
or Coursier). By default Cargo rebuilds the local generator as needed.
To use the [installed CLI](../../docs/usage/rust-install.md) without Cargo:

```bash
SMITHPLATES_BIN="$(command -v smithplates)" ./scripts/run-example-build.sh all
```

For Python and TypeScript, edit each project's `smithy-build.json.template`.
The [config renderer](../../scripts/render-smithy-build.sh) writes
`plugins.smithplates` to `build/smithy/settings.json`, imports the
[trait models](../../rust/traits/models/) and configures `run::smithplates`
in `smithy-build.json`. Smithy sends the projected model to the Rust CLI.
The build script copies generated files from `build/smithy/source/smithplates/`
into each project.

Run `./validate --target examples` to rebuild, regenerate and test the projects.

## Layout

```
petstore-smithy-spec/
  petstore/
    api/                     namespace petstore.api
      api-types.smithy       enums, errors, unions, shared HTTP value types
      api.smithy             HTTP operations (REST + `@websocket`), request/response shapes
                             (`UpdatePet` uses `@nestedProperties` on `@httpPayload`)
      http-service.smithy    `@httpService` Petstore service
    db/                      namespace petstore.db
      db-types.smithy        SQL column/value types
      database.smithy        `@sqlTable` schema and `@sqlService` repositories
                             (`OrderLine.id` uses `@sqlAutoIncrement`)
```
