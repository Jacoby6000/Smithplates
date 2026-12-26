# Bundled templates and golden fixtures

Edit [Askama templates](../rust/generator/templates/) and
[Rust renderers](../rust/generator/src/) to change generated source. The
[generator build](../rust/generator/build.rs) embeds these language resources:

- `<language>/base_config.json` defines naming and type rules.
- `<language>/src/**/outputs.json` lists artifacts, bindings and output paths.
  Bundled `.ssp` names identify Rust renderers.
- Other files under `<language>/src/` supply helpers copied verbatim.

| Fixtures | Generated output |
| --- | --- |
| [Python](python/tests/) | SQLite and PostgreSQL repositories, migrations and tests; FastAPI servers, HTTPX/HTTPX2 clients, Pydantic models, WebSockets and optional OpenTelemetry helpers |
| [Rust](rust/tests/) | Async reqwest JSON clients and serde models for inclusion in an existing crate |
| [TypeScript](typescript/tests/) | Axios or fetch clients, models and WebSocket clients |

## Compare and update goldens

Run from the repository root with the [required tools](../CONTRIBUTING.md#tools-by-target):

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh
./validate --target templates
```

The golden script builds the Rust CLI and [projects](../scripts/rust-parity/project.sh)
every `<language>/tests/<fixture>/smithy/` with the bundled traits. It extracts
`plugins.smithplates` from each fixture's `smithy-build.json`. A quoted glob
limits which fixtures the CLI generates and [compares](../scripts/rust-parity/compare.sh).
The comparison checks paths and file contents against tracked files in
`expected/`, applying Ruff to Python and rustfmt to Rust before comparing contents.

Find the `Report:` directory in the console output. Under `<language>/<fixture>/`,
inspect `diff`, `stderr` and `output/`. For intentional changes, copy reviewed
files from `output/` into `expected/`, remove obsolete files and stage path
changes before rerunning. The script leaves `expected/` untouched.

`./validate --target templates` also runs the [language harnesses](../language-test-harnesses/).
See [template authoring](../docs/contributing/template-authoring.md) for renderer changes.
