# Integration

Use one Smithy projection to generate Python repositories, a FastAPI server
and clients for Python and TypeScript. Keep `smithy-build.json`, the models
and the generator settings in your project. For a smaller example, see
[Getting started](getting-started.md).

For a Java database layer, add [`java.sql`](java-jpa.md) to the same settings
and register the generated entities with your Jakarta Persistence provider.

## Local development

1. [Install the CLI](rust-install.md) or [build it from source](rust-run.md#prepare-the-command-and-settings).
   Copy the binary to `tools/smithplates` and its trait models to `traits/`.
2. Put application IDL under `model/`. Import the trait models once.
3. Create the two files below. Run `smithy build --projection source --plugin smithplates`.
   For an existing projection, use `./tools/smithplates --settings settings.json --output out < model.json`.

Rebuild the binary after changing bundled templates or Rust code. For
[external templates](rust-custom-templates.md), rerun generation after each edit.

## Version alignment

Pin the executable and [trait definitions](../../rust/traits/models/) to
the same checkout or archive. Java Smithy CLI 1.71.0 is the tested host.
If upgrading from the [v0.12.1 plugin](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/integration.md),
[compare the generated trees](rust-migration.md) before switching.

## Combined `smithy-build.json` example

In `smithy-build.json`, use `run::smithplates` to send the projected model
to the CLI. The alias `smithplates` selects the artifact directory.

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::smithplates": {
      "command": ["./tools/smithplates", "--settings", "settings.json"]
    }
  }
}
```

Save the language settings in `settings.json` alongside `smithy-build.json`.
See [Configuration](configuration.md) for selectors and package overrides.

```json
{
  "python": {
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "postgres": { "enable": true, "migrationLocation": "db/migrations/postgres" },
      "rootNamespace": "generated",
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    },
    "http": {
      "rootNamespace": "generated",
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  },
  "typescript": {
    "http": {
      "rootNamespace": "generated",
      "client": { "httpLibrary": "fetch" },
      "outputs": [
        { "sourceOutputDir": "typescript/src/generated", "testOutputDir": "typescript/tests" }
      ]
    }
  }
}
```

### What this generates

| Concern | Config | Typical output (under `build/smithy/source/smithplates/`) |
|---------|--------|----------------------------------------------------------|
| Schema migrations | `python.sql.<dialect>` | Versioned `.sql` files under each `migrationLocation` |
| Forward migrations | `python.sql.migrationDiff` | `<outputDirectory>/<dialect>/v0000000002_model_diff.sql` for revision 2 |
| Ordered migrations | `python.sql.migrationEngine.enabled: true` | [Run at startup](sql-plugin.md#ordered-migrations) to check the live schema and file history, then apply pending SQL for the selected dialect. |
| SQL repositories | `python.sql` | Namespace-aware models, protocol, dialect implementations, migration services, and derived-query tests — see [SQL plugin](sql-plugin.md) |
| FastAPI server | `python.http.server` | Route groups, protocols, app wiring, optional `websocket_routes.py` |
| Python HTTP client | `python.http.client` | httpx route-group clients, registry, optional WebSocket client |
| TypeScript HTTP client | `typescript.http.client` | axios or fetch clients + shared models |
| Shared HTTP models / `HttpProblem` | `http` (server and/or client) | Per-shape models under the Smithy namespace; shared `HttpProblem` under `<sourceOutputDir>/smithplates/codegen/http/` |

Default Python import packages include the Smithy service namespace (for example `generated.example` for namespace `example`). Explicit `packageName` overrides replace that derived package; filesystem paths still follow the Smithy namespace. See [Configuration — Namespace-aware layout](configuration.md#namespace-aware-layout).

Bundled artifact lists come from each template root's `outputs.json` deck. Users do not list individual artifacts in `smithy-build.json`. To append or override bundled outputs, use `additionalTemplatesDirectory` ([Configuration — Custom codegen outputs](configuration.md#custom-codegen-outputs), [Custom templates](custom-templates.md)).

Copy or project artifacts from the Smithy build output tree into your repository layout as needed.

For [incremental upgrades](sql-plugin.md#forward-migrations), check in the
previous release's projected JSON model. Set `python.sql.migrationDiff` to
`{"baseline":"schema/previous.json","version":2,"outputDirectory":"upgrades"}`.
Keep each dialect's versioned scripts separate from bootstrap snapshots.
If generation flags an unsafe change, supply the revision's complete SQL
or document completed work with [`@sqlManualMigration`](sql-plugin.md#manual-revisions).
To run the scripts at startup, enable `python.sql.migrationEngine.enabled`.
Package the **original** baseline and all subsequent upgrade files in one
flat directory per dialect. Keep rebuilt snapshots outside that directory.

### Modeling reminders

Annotate HTTP API services with `@httpService` (`use smithplates.codegen.http#httpService`). The trait accepts an optional `serialization` field (default `"json"`). Operations use Smithy `@http` bindings and `@tags` for route grouping. Output structures may declare a fixed response header with `@httpStaticHeader`. Service error structures with `@error` may use `@httpProblem` for RFC 9457 problem details. Bidirectional endpoints use `@websocket` (see [HTTP plugin — Websockets](http-plugin.md#websockets)). Nested payload flattening uses Smithy `@nestedProperties` on a single `@httpPayload` member (see [HTTP plugin — Nested payload bodies](http-plugin.md#nested-payload-bodies)).

## OpenAPI projection transforms

Generate applications from the original projection. For [OpenAPI](openapi.md),
stage an API-only projection with `smithplates --openapi`. The command
adds missing `@httpError` and `@restJson1` traits and removes selected
codegen traits. It preserves `@websocket`. Sibling plugins still see the
original model, so run Smithy's OpenAPI plugin in a second build with the
staged `model.json` as its only source. See the [Petstore commands](../contributing/rust-openapi.md).

### OpenAPI Generator coordination

Smithplates generates FastAPI server wiring and HTTP clients directly from
Smithy. Configure `<language>.http.client` in `settings.json` for Python,
TypeScript or [Rust](rust-http-client.md). Use OpenAPI Generator to compare
clients built from the exported document.

The petstore references use this split:

| Concern | Tool | Output |
|---------|------|--------|
| FastAPI server wiring | Smithplates HTTP server codegen | `example/python/src/generated/petstore/api/petstore/` |
| Shared HTTP models | Smithplates HTTP codegen | `src/generated/petstore/api/` in each project |
| httpx async HTTP client | Smithplates HTTP client codegen (Python) | `example/python/src/generated/petstore/api/petstore/client/` |
| fetch HTTP client | Smithplates HTTP client codegen (TypeScript) | `example/typescript/src/generated/petstore/api/petstore/` |
| OpenAPI document + reference Python client | Smithy OpenAPI plugin + OpenAPI Generator | `example/openapi-reference-python/` |

Keep OpenAPI projections scoped to API Smithy sources only. Do not include SQL Smithy files in the OpenAPI projection, and keep hand-written adapters responsible for mapping generated API models to generated DB models.

## HTTP and SQL model separation

When a project uses both `<language>.http` and `<language>.sql`, **keep HTTP API models and database models in separate Smithy namespaces**.

| Layer | Smithy namespace (example) | Traits | Purpose |
|-------|----------------------------|--------|---------|
| HTTP API | `example.api` | `@httpService`, `@http`, `@tags`, optional `@websocket` / `@httpProblem` | Wire contract, request/response shapes, HTTP errors |
| Database | `example.db` | `@sqlTable`, `@sqlService`, `@sqlDerive*` | Tables, repository operations, column/JSON types |

**Conventions:**

- Do **not** put `@httpService` operations and `@sqlTable` / `@sqlService` shapes in the same namespace, and do **not** reuse the same structure or enum shapes across HTTP and SQL (even when field names match). HTTP payloads and persistence models evolve on different schedules; sharing Smithy shapes ties codegen and migrations to the wire format.
- Duplicate enums and value types per namespace when both layers need similar concepts (for example `PetStatus` in `example.api` and `example.db`). It is fine for them to differ (API `PetAttributeList` vs DB `PetTags`, and so on).
- Translate between HTTP and SQL in **hand-written application code** (protocol implementations, repository facades, mappers). Generated HTTP route modules should call into generated repository services through that boundary, not by importing one generated model tree from the other.
- OpenAPI export projections should list **API sources only** (for example `api-types.smithy`, `api.smithy`, `http-service.smithy`) and target the HTTP service shape id (for example `example.api#ExampleService`). Do not include SQL Smithy files in OpenAPI projections.

The [Python petstore reference](../../example/python/) demonstrates this layout: `petstore.api` for HTTP/OpenAPI codegen and `petstore.db` for schema/repository codegen, with mapping in `src/server/repository_service.py`.

## Plugin outputs summary

Paths below assume the `source` projection and `run::smithplates` alias.
For direct generation, replace `build/smithy/source/smithplates/` with `--output`'s directory.

| Plugin | Build output directory | Pipeline path | Contents |
|--------|------------------------|---------------|----------|
| `smithplates` | `build/smithy/source/smithplates/` | Schema and migrations | Versioned migration `.sql` files under each dialect `migrationLocation` |
| `smithplates` | `build/smithy/source/smithplates/<sourceOutputDir>` and `.../<testOutputDir>` | SQL database service codegen | Namespace-aware query models, interfaces, dialect implementations, migration services, `conftest.py`, and derived-query integration tests |
| `smithplates` | `build/smithy/source/smithplates/<sourceOutputDir>` and `.../<testOutputDir>` | HTTP service/client codegen | FastAPI routes/protocols/app wiring/WebSockets (Python); HTTP clients (Python/httpx, TypeScript axios/fetch); shared models and `HttpProblem` helpers per `@httpService` |

The imported models define `@httpService`. Only the OpenAPI example needs AWS protocol traits.

See [Architecture](../contributing/rust-generator.md) for the pipeline and [SQL](sql-plugin.md) / [HTTP](http-plugin.md) for feature behavior.

<a id="spi-registration"></a>

## Host integration

Java Smithy uses its built-in [`run` plugin](rust-run.md#run-with-java-smithy).
Rust hosts can [embed the generator](rust-embedding.md) and register the
trait definitions with their own assembler.
