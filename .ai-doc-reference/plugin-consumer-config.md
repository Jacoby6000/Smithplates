# Consumer settings and host integration

Use the [configuration reference](../docs/usage/configuration.md) for complete
examples and the [support matrix](../docs/usage/support.md) for target limits.

## Which object goes where

- **CLI:** `smithplates --settings settings.json --output out < model.json`
  reads a projected Smithy 2.0 JSON AST. `settings.json` starts with language
  keys. When [migrating](../docs/usage/rust-migration.md), extract the value
  of `plugins.smithplates` and omit both wrappers.
- **Java Smithy:** import the [trait models](../rust/traits/models/) during
  assembly. Configure `plugins["run::smithplates"].command` in
  `smithy-build.json` to invoke the CLI with `--settings`. Omit `--output`
  to use the host's plugin directory. See [run with Java Smithy](../docs/usage/rust-run.md#run-with-java-smithy).
- **Rust host:** register `smithplates_traits::MODELS`, pass the same settings
  value and project root to `Generator::new`, then call `generate` with the
  projection. The host publishes the returned artifacts. See [embedding](../docs/usage/rust-embedding.md).

The aggregate links the [single-target generators](../docs/usage/rust-run.md#run-one-generator)
in process. Keep existing language keys. Use `providers::Composition` only
when adding [host-supplied results](../docs/usage/rust-embedding.md#include-installed-providers).

The CLI resolves relative settings and template paths from `SMITHY_ROOT_DIR`
or the working directory. An explicit relative `--output` starts at the
working directory. Use a clean [output root](../docs/usage/configuration.md#output-root);
obsolete files can survive a rerun.

## Settings scope

[`settings::normalize`](../rust/generator/src/settings.rs) collects configuration
errors before model and deck loading. Diagnostic paths retain the `smithplates.`
prefix. Use exact field spellings.

| Scope | Checks and defaults |
| --- | --- |
| Language | Configure `sql`, `http` or both. Set `enableExternalTemplates` here for filesystem decks. Python `openTelemetry` defaults resolve per field at `sql`, `http.server` and `http.client`; [signals and helpers](../docs/usage/python-opentelemetry.md). |
| `sql` | Python models and protocols work without a dialect. Set `sqlite.enable` or `postgres.enable` and a `migrationLocation` directory for each enabled dialect. Languages enabling the same dialect must agree on its location. [SQL settings](../docs/usage/configuration.md#sql-settings) |
| `http` | Configure `server`, `client` or both. Python `namespacePackages: true` omits the namespace initializer. `modelsPackageName` controls model imports. [HTTP settings](../docs/usage/configuration.md#http-settings) |
| `http.server` | Bundled Python defaults to `webFramework: "fastapi"`. See [validation policies](../docs/usage/python-model-policies.md). |
| `http.client` | Python defaults to `httpx` and `async`; also supports `httpx2`, `sync` and `both`. TypeScript requires `httpLibrary: "fetch"` or `"axios"`. [Rust](../docs/usage/rust-http-client.md) defaults to async reqwest and needs one selected service per entry. |
| `rust.http.client` for [GET payloads](../docs/usage/rust-http-client.md#get-payloads) | `bindingsOnly: true` emits `bindings.rs` alone; omit `httpLibrary` and `mode`. For blocking output set `httpLibrary: "ureq"` and `mode: "sync"`. Reject `both`, literal `ureq.sync` and blocking reqwest. |

## Output selection

Each feature owns a nonempty `outputs` array. HTTP sides share `http.outputs`.
See [entry validation](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/settings/outputs.rs) and
[split HTTP output](../docs/usage/http-plugin.md#split-http-output).

- Set `sourceOutputDir` and `testOutputDir` per entry. Explicit HTTP `targets`
  allow `testOutputDir` to default to `tests`. `packageName` on the entry
  overrides the SQL or HTTP side's package. `rootNamespace` belongs on `sql`
  or `http` and defaults to `generated` for bundled languages.
- Omitted or empty `services` selects all. Use absolute IDs to disambiguate
  bare names. An unmatched service filter alone produces a warning. A `tags`
  filter selects operations by their first tag and can skip an entry. The
  CLI fails if generation produces no files.
- HTTP `targets` selects `client`, `server`, `models` or `runtime`. Configure
  each requested side. Exact `namespaces` requires `targets: ["models"]`.
  Each supplied selector must contain at least one nonblank string.
- Selection follows feature validation. SQL migrations cover all projected
  tables and use paths relative to the output root.

## Custom outputs

On `sql`, `http.server` or `http.client`, set `additionalTemplatesDirectory`
to append or override entries, or `templateDirectory` to replace the deck.
`classpath:` identifies embedded resources. A new language needs matching
`base_config.json` files beside its replacement decks. See the
[deck contract](codegen-output-deck.md), [external template guide](../docs/usage/rust-custom-templates.md)
and [authentication restrictions](../docs/usage/http-plugin.md#authentication).
