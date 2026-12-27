# Contributing to Smithplates

## Validate a change

Run from the repository root. `./validate` uses tools on your `PATH` by default.
Start with the Rust workspace for generator changes:

```bash
./validate --target plugin
```

Install [rustup](https://rustup.rs/) and a C linker. Run Cargo from `rust/` so
rustup reads the [workspace toolchain](rust/rust-toolchain.toml). The `plugin`
target runs these checks:

```bash
cd rust
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For full validation, return to the repository root and run `./validate`.
This includes generated-code tests and regenerates files under `example/`.
Review your working tree before and after running it.

| Target | Coverage |
| --- | --- |
| `all` (default) | Rust workspace, templates and examples |
| `plugin` or `generator` | Rust workspace only |
| `templates` | All golden fixtures and language harnesses |
| `python` | SQL and HTTP fixtures, Ruff, mypy, pytest and OpenTelemetry |
| `python/db` | SQL fixtures and both database harnesses |
| `python/db/sqlite`, `python/db/postgres` | SQL fixtures and the selected database harness |
| `typescript` | TypeScript type checking and fetch, Axios and WebSocket tests |
| `rust` | Generated reqwest client, formatting, Clippy and loopback tests |
| `examples` | Python, TypeScript and OpenAPI reference examples |
| `examples/python`, `examples/typescript` | Selected example; Python tests also use the OpenAPI reference client |

`lint` (alias `build`) checks formatting, Clippy, checked-in language fixtures
and regenerated examples within the target. `test` runs the selected tests.
The full language harnesses include linting on fresh output, so `lint,test`
(the default) runs those linters once.

```bash
./validate --help
./validate lint --target python/db/sqlite
./validate test --target typescript
./validate --target rust
./validate --target examples/python
```

PowerShell uses the same Bash scripts. Run it in an environment with Bash
and the tools below available, such as Linux or WSL.

```powershell
.\validate.ps1 -Target plugin
.\validate.ps1 test -Target typescript
```

### Tools by target

- Use Bash 4+, Git and GNU command-line tools (`find`, `tar`, `realpath`).
- Golden tests use JDK 17, Coursier (`coursier`) and `jq` to project Smithy
  fixtures. The projection step processes all models even for a single language.
- Python uses `uv`. PostgreSQL and telemetry tests need a running Docker
  daemon. `python/db/sqlite` works without Docker.
- TypeScript uses Node.js and npm. The Rust client harness uses its
  [own pinned toolchain](language-test-harnesses/rust/rust-toolchain.toml).
- Examples use Java Smithy CLI 1.71.0 (`smithy` or `SMITHY_BIN`, with
  Coursier as a fallback). OpenAPI generation also uses `curl` to download
  the generator on first use.

## Generator and template changes

- [Rust generator](docs/contributing/rust-generator.md): workspace layout,
  rendering stages and integration tests. Code lives in
  [`rust/generator/src/`](rust/generator/src/), typed templates in
  [`rust/generator/templates/`](rust/generator/templates/), and Smithy
  trait models in [`rust/traits/models/`](rust/traits/models/).
- [`templates/<language>/`](templates/) holds naming and type settings,
  `outputs.json` decks, verbatim assets and `tests/<fixture>/`. Each fixture
  supplies `smithy/`, `smithy-build.json` and, for successful generation,
  an `expected/` tree.
- [Language harnesses](language-test-harnesses/) check generated code.
  [Example harnesses](example-harnesses/) exercise complete projects.

To check output without running language tests, pass a quoted fixture glob
or omit it to compare every fixture:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh
```

The script builds the local CLI, runs [projection](scripts/rust-parity/project.sh)
and [comparison](scripts/rust-parity/compare.sh), and prints `Report:`.
Inspect `<report>/<language>/<fixture>/diff`, `stderr` and `output/`.
The comparison checks paths and contents against tracked files. Review
intentional changes to `expected/` and stage new paths before rerunning.

`./validate test --target templates` passes that run's report to
[`run-harnesses.sh`](scripts/rust-parity/run-harnesses.sh). It stages fresh
output under `rust/target/rust-parity/` and prints the harness directory.
Check `logs/` there for failures. Database targets compare all Python SQL
fixtures, then run the filtered Python harness on the matching checked-in
files. See [fixture parity](docs/contributing/rust-parity.md) for details.

## Hooks and documentation

Run `pre-commit install` to enable the [local hooks](.pre-commit-config.yaml).
They check Rust formatting and Clippy, the Rust client harness, golden
fixtures and documentation according to the files changed.

Update [usage docs](docs/usage/) and [contributor docs](docs/contributing/)
with behavior changes. After editing [reusable Markdown](docs/reusable-components/),
run `python3 scripts/sync_reusable_components.py` and review the affected files.
