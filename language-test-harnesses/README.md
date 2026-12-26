# Language test harnesses

Run from the repository root. See [tools by target](../CONTRIBUTING.md#tools-by-target)
for prerequisites.

```bash
./validate --target templates
```

This builds the Rust CLI, [compares golden fixtures](../templates/README.md#compare-and-update-goldens)
and runs the harnesses on fresh output. To focus on one language:

| `./validate --target` | Checks |
| --- | --- |
| `python` | [Ruff, mypy and pytest](python/) for SQL and HTTP, plus [OpenTelemetry](python-otel/) tests with default, HTTPX2, metrics-only and traces-only settings |
| `typescript` | [TypeScript](typescript/) type checks for fixtures with `tsconfig.json` and `tsx` tests for the fetch client |
| `rust` | [Generated reqwest client](rust/): rustfmt, Clippy, locked builds and loopback HTTP tests |

`python/db`, `python/db/sqlite` and `python/db/postgres` compare all SQL
fixtures, then run the selected database checks against the checked-in
`expected/` trees. SQLite works without Docker. PostgreSQL and OpenTelemetry
tests require Docker.

## Inspect a run

`Report:` points to comparison results. The [harness runner](../scripts/rust-parity/run-harnesses.sh)
copies each selected language's generated files and tracked tests into an
isolated directory under `rust/target/rust-parity/`. Look under `logs/` in
the printed `Harness:` directory. The [telemetry build](../scripts/rust-parity/build-telemetry.sh)
generates its variants separately from the [demo model](../example/python-otel/model/).

To repeat a harness, pass the `Report:` path and language to
`./scripts/rust-parity/run-harnesses.sh`. For example, use
`./scripts/rust-parity/run-harnesses.sh "$report" typescript` after setting
`report` to the directory from a full TypeScript comparison. The runner
requires every successful fixture for that language.

For complete petstore projects, run `./validate --target examples`.
