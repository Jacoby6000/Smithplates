# Limitations

<a id="current-language-and-framework-support"></a>
<a id="common-pitfalls"></a>

See the [support matrix](support.md) for bundled targets and runtime
requirements, [common pitfalls](getting-started.md#common-pitfalls) for
setup issues and the [migration guide](rust-migration.md) for changes from v0.12.1.

## Migrations

The default SQLite and PostgreSQL [migration runners](../../rust/generator/templates/sql_support/migrations.py.askama)
register only `v1_initial_schema.sql` in `MIGRATION_SPECS`. They record
the applied version and schema hash in `_smithplates_migrations`.
`migrate_all()` skips unregistered files; `list_migration_files()` rejects
unexpected `.sql` files. For new databases, enable the [ordered migration
engine](sql-plugin.md#ordered-migrations) to apply additional SQL files.
It requires its own history format and a dedicated schema.

Optional [forward migration generation](sql-plugin.md#forward-migrations) compares
projected models. It does not inspect a live database or run upgrade SQL.

## SQL service generation

Enable a [dialect](configuration.md#sql-settings) for repository implementations.
Without one, you can still generate shared models and protocols. Implement
custom queries in your application.

## Generated tests

Generated SQL tests exercise derived queries. HTTP golden tests compare
rendered files. Test application behavior in your own suite.

## HTTP service generation

FastAPI routes call generated protocols. [Implement the protocols](http-plugin.md#application-wiring)
in your application.

## HTTP client generation

Check [authentication and transport limits](support.md#http-bindings-and-runtime-requirements)
and the [Rust client's supported shapes](rust-http-client.md#supported-subset-and-explicit-exclusions)
before selecting a [client library](configuration.md#http-settings).

## OpenAPI coordination

Generate code from the original model. `smithplates --openapi` writes a
separate `model.json`; a sibling plugin still receives the original model.
Use a [second Smithy build](../contributing/rust-openapi.md) for export.

## Codegen extension residuals

- New languages need a [replacement deck](configuration.md#templatedirectory-full-deck-replacement)
  with `outputs.json` and `base_config.json`.
- External templates support a [checked subset of Askama](rust-custom-templates.md#expressions-and-control-flow).
  For literal files, including binary data, use [static entries](custom-templates.md#output-objects).
- Bundled Python SQL `enum` and `intEnum` generation runs separately from
  the deck. [Replacement decks](custom-templates.md#sql-enum-side-path) must provide any required enum outputs.
- The CLI preserves stale files in existing output directories. [Run in a clean directory](rust-run.md#output-and-errors)
  and publish only after successful generation.

## Project naming

The executable is `smithplates`. In `run::smithplates`, the suffix is a
Smithy alias. Changing it changes the artifact directory. The `rust` key
in `settings.json` selects the generated client language.
