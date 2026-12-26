# Limitations

See the [support matrix](support.md) for bundled targets and the
[migration guide](rust-migration.md) for changes from v0.12.1.

## Common pitfalls

See [Getting started — Common pitfalls](getting-started.md#common-pitfalls) for the consumer-facing checklist (namespaces, strict config, migrations, OpenAPI + `@websocket`, and more).

## Current language and framework support

- Bundled SQL service templates are Python-only.
- Bundled HTTP **server** templates are Python/FastAPI-only (including `@websocket` route wiring).
- Bundled HTTP **client** templates: Python/HTTPX or HTTPX2 and TypeScript (axios or fetch), including WebSocket clients when the service declares `@websocket` operations.
- Rust supports a [bounded async reqwest client](rust-http-client.md) without WebSockets.
- New languages need a `templateDirectory` with `outputs.json` and `base_config.json`. See [custom templates](rust-custom-templates.md).

## Migrations

Smithplates currently generates:

- build-time initial schema migration files such as `v1_initial_schema.sql`;
- Python SQLite and Postgres migration services that apply the generated migration and track `_smithplates_migrations`.

The [migration runner](../../rust/generator/templates/sql_support/migrations.py.askama)
lists only `v1_initial_schema.sql` in `MIGRATION_SPECS`. Adding a file to
the directory does not register it. Manage later migrations separately;
Smithplates does not compute schema diffs.

## SQL service generation

Dialect-specific SQL service implementations require enabled dialects. Shared model and protocol generation can run without enabled dialects; this is useful for publishing common interfaces or custom implementations.

Generated derived SQL focuses on supported derive traits and the configured dialect renderers. Hand-written custom SQL is outside the bundled Python DB templates today.

## Generated tests

Generated SQL integration tests cover derived-query happy paths for supported Python DB variants. They are strongest as generated-code smoke tests and examples, not as a substitute for application-specific tests.

HTTP golden tests currently focus on render output. Application behavior should be tested in consumer code or example harnesses.

## HTTP service generation

HTTP service generation targets server-side Python/FastAPI wiring (REST route groups plus optional `@websocket` handlers). Generated route modules call generated protocol boundaries. Application behavior still belongs in hand-written protocol implementations.

## HTTP client generation

Configure `<language>.http.client` in [settings.json](configuration.md):

- Python: `httpLibrary: "httpx"` (default) or `"httpx2"`, with REST `mode: "async"`, `"sync"`, or `"both"` (default `"async"`). WebSocket clients remain asynchronous.
- TypeScript: `httpLibrary: "fetch"` or `"axios"`.
- Rust: `httpLibrary: "reqwest"`, async JSON only. Select one service per
  output and include the generated `mod.rs` in an existing crate.

OpenAPI Generator remains useful for external consumers and languages without a bundled Smithplates client.

## OpenAPI coordination

Generate code from the original model. `smithplates --openapi` writes a
separate `model.json`; a sibling plugin still receives the original model.
Use a [second Smithy build](../contributing/rust-openapi.md) for export.

## Codegen extension residuals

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
