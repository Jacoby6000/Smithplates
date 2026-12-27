# Testing

## Primary entry point

Run `./validate` at the repository root for the workspace, generated code
and examples. It uses local tools by default and regenerates examples.
See [Contributing](../../CONTRIBUTING.md) for prerequisites and all targets.

## Choosing what to run

| Change | Focused check from the repository root |
| --- | --- |
| Generator, settings, planner or traits | `./validate --target generator` |
| [Documentation and runnable tutorials](docs-maintenance.md#avoid-drift) | `bash scripts/check-docs.sh` after building the debug CLI |
| All generated output and language harnesses | `./validate --target templates` |
| SQL and one database | `./validate --target python/db/sqlite` or `./validate --target python/db/postgres` |
| Python HTTP, SQL and OpenTelemetry | `./validate --target python` |
| TypeScript clients | `./validate --target typescript` |
| Generated Rust client | `./validate --target rust` |
| Documentation | `python3 scripts/sync_reusable_components.py --check` and `git diff --check` |

## Unit tests

From `rust/`, filter the generator's library tests by module or select an
integration test binary:

```bash
cargo test --locked -p smithplates --lib http_validate::
cargo test --locked -p smithplates --lib sql_ir::
cargo test --locked -p smithplates --test split
```

[`split.rs`](../../rust/generator/tests/split.rs) exercises output selection
through the public API. See [Rust generator architecture](rust-generator.md)
for tests that require projected fixtures or a Java Smithy host.

## Golden render tests

From the repository root, compare a single case, a quoted glob or every case:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh 'typescript/*'
./scripts/run-template-golden-tests.sh
```

The script builds the CLI and projects all fixtures before applying the
comparison filter. Under the printed `Report:` directory, open
`<language>/<case>/diff` for path and content changes, `stderr` for generator
errors and `format.log` for formatter errors. Inspect `output/` before
[updating a golden case](template-authoring.md#adding-or-updating-a-golden-case).

The comparator checks tracked paths and normalized bytes. Its fixture
projector relaxes Smithy validation for compatibility. Run the
[Java Smithy checks](rust-java.md) for host validation and `run::` behavior.

## Dialect integration tests

See [integration tests](integration-tests.md) for the difference between
database targets and running all generated Python tests. SQLite alone
works without Docker.

## Example tests

Run `./validate --target examples/python` or `./validate --target examples/typescript`
from the repository root for changes to Petstore wiring and client/server
interaction. Python example tests also use the OpenAPI reference client.
See [OpenAPI staging](rust-openapi.md) for an export-only check.

## CI

The [Rust generator workflow](../../.github/workflows/rust-generator.yml)
checks pull requests and pushes to `main`. It includes comparisons across
entry points, language harnesses and offline package verification.
See [Rust distribution](rust-distribution.md) for archive builds.

The previous plugin's test commands are in the
[v0.12.1 testing guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/testing.md).
