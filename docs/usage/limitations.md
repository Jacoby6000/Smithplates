# Limitations

<a id="current-language-and-framework-support"></a>
<a id="common-pitfalls"></a>

These limits apply to the **Rust generator preview**, not the
[historical Scala plugin](rust-migration.md). Check the [target matrix](support.md)
for runtime choices or [common setup problems](getting-started.md#common-pitfalls)
if the build fails.

## Migrations

**Don't apply a new full snapshot and its incremental changes to the
same database.** They describe the same changes twice.

| Component | What it does | What it doesn't do |
| --- | --- | --- |
| `v1_initial_schema.sql` | Describes all projected tables for a fresh database. | Preserve an earlier snapshot when regenerated or limit tables by service filter. |
| [Default Python runner](../../rust/generator/templates/sql_support/migrations.py.askama) | Registers only the initial file in `MIGRATION_SPECS`. Records version and schema hash in `_smithplates_migrations`. | Discover upgrades. `migrate_all()` skips unregistered files; `list_migration_files()` rejects unexpected `.sql` files. |
| [`migrationDiff`](sql-plugin.md#forward-migrations) | Compares two projected models and emits forward SQL for supported changes. | Inspect a live database, infer the baseline generator version or execute the SQL. |
| [Ordered Python runner](sql-plugin.md#ordered-migrations) | Applies a reviewed file sequence and checks history and schema drift. | Adopt the default runner's history in place or undo earlier committed files after a later failure. |

Start the ordered runner with an empty SQLite database or dedicated empty
PostgreSQL schema. Preserve the original initial file and every applied
revision. Back up application data before testing any migration.

## SQL service generation

`@sqlTable` alone doesn't create a Python repository. Model an `@sqlService`
and enable a [dialect](configuration.md#sql-settings) for its implementation.
Without a dialect you can still generate models and protocols. Supply
custom query logic yourself. [Java SQL](java-jpa.md) generates entities,
not repositories, tests or a configured persistence unit.

## Generated tests

Python [SQL integration tests](sql-plugin.md#run-the-generated-tests)
exercise one eligible table per service, not every query or composite
key. HTTP golden tests compare generated files; they don't exercise your
application. Test your service implementations, credentials and database
changes separately.

## HTTP service generation

The bundled server is FastAPI only. Generated routes validate and dispatch
requests. Your application must [implement the service protocols](http-plugin.md#application-wiring)
and supply business logic. WebSocket operations don't also get REST routes.

## HTTP client generation

- Python `sync` applies to REST, not WebSockets. Don't mix HTTPX and HTTPX2
  objects in one generated client.
- Use Fetch instead of axios for authenticated TypeScript REST. Neither
  supports authenticated WebSockets. Use Python for [blob payloads](http-plugin.md#binary-and-streaming-payloads).
- The [Rust subset](rust-http-client.md#supported-subset-and-explicit-exclusions)
  excludes recursion, timestamps, streaming, WebSockets and constraints
  such as `@length`. The generator rejects incompatible models rather than
  producing partial Rust bindings.

## OpenAPI coordination

`--openapi` writes a transformed `model.json`; it doesn't export an
OpenAPI document or change the model seen by sibling plugins. Generate
application code from the original projection. Export the staged model
in a [second Smithy build](openapi.md).

<a id="codegen-extension-residuals"></a>

## Custom templates and files

- A new language needs a [full replacement deck](configuration.md#templatedirectory-full-deck-replacement)
  and `base_config.json`. External sources use a [checked Askama subset](rust-custom-templates.md#expressions-and-control-flow),
  not arbitrary Rust or Scala. Use [static entries](custom-templates.md#output-objects)
  for literal bytes.
- Bundled Python SQL `enum` and `intEnum` files are generated separately.
  A [replacement deck](custom-templates.md#sql-enum-side-path) must provide
  the enum files it needs. HTTP template changes can also affect
  [authentication support](http-plugin.md#authentication).
- The CLI doesn't remove stale files. [Use a clean destination](rust-run.md#output-and-errors)
  and publish only after successful generation.

## Project naming

`smithplates` is the executable. The suffix in `run::smithplates` is a
Smithy plugin alias; changing it changes the artifact directory. The
`rust` settings key requests Rust client code, not the Rust executable.
