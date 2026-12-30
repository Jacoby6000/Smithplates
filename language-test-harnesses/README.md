# Test freshly generated code

Use these harnesses to check whether generated files compile and behave as
expected. A [golden comparison](../templates/README.md#compare-and-update-goldens)
alone checks paths and contents. For complete applications, use the
[example harnesses](../example/README.md#check-all-petstore-projects) instead.

From the repository root with the [projection and build tools](../templates/README.md#compare-and-update-goldens),
`uv`, Python 3.12+, Node.js 22, npm and Docker running:

```bash
./validate --target templates
```

This builds the local generator, compares all fixtures, then runs five
harnesses, up to two at a time. Set `SMITHPLATES_HARNESS_JOBS=1` to run
serially. Run only trusted output: the harnesses execute generated code
and can start containers. See [resource measurements](../docs/contributing/rust-parity.md#choosing-the-suite-limit).

| Scope | Checks | Focused command from the repository root |
| --- | --- | --- |
| [Java](java/) | JDK 17 compiles JPA entities against Jakarta Persistence 3.2; assertions check mappings, converters and callbacks | [Run just the Java harness](../docs/contributing/integration-tests.md#java-entities-only) |
| [Python](python/) | Ruff, strict mypy and pytest for SQL, FastAPI and HTTP clients | `./validate --target python` |
| [OpenTelemetry](python-otel/) | API-only and SDK checks, including HTTPX2, metrics-only and traces-only variants | `./language-test-harnesses/python-otel/run-tests.sh` with the [example build tools](../example/README.md#build-tools) |
| [TypeScript](typescript/) | `tsc` and `tsx` tests for fetch, Axios and WebSockets | `./validate --target typescript` |
| [Rust](rust/) | rustfmt, Clippy, locked Cargo builds and loopback reqwest tests | `./validate --target rust` |

For SQLite without Docker, use `./validate --target python/db/sqlite`.
The [database targets](python/) compare all SQL cases but run the selected
checks on **checked-in** fixtures. PostgreSQL and telemetry need Docker.
Likewise, `./validate lint --target templates` checks existing trees, not
fresh generation.

## Inspect a run

1. Find `Report:` in the output. Expect `0 failed out of …`. For a failed
   comparison, open `<language>/<fixture>/diff` and `stderr` there.
2. Find `Harness:` for each selected suite. The [runner](../scripts/parity/run-harnesses.sh)
   copies its tracked harness and case tests to a private directory under
   `rust/target/rust-parity/`. It fills the staged `expected/` directories
   from the report's `output/` trees. It doesn't replace checkout fixtures.
3. Expect `PASS` for each selected task. For `FAIL`, open the printed
   `logs/<language>-stage.log`, `logs/<language>-run-tests.log` or
   `logs/<language>-run-linters.log`.
   `Missing or failed generation` means the report lacks a successful
   output for a required case.

To repeat tests without another comparison, set `REPORT` to the directory
printed after `Report:`. For example, after a full TypeScript comparison:

```bash
./scripts/parity/run-harnesses.sh "$REPORT" typescript
```

Use a complete report for each selected language, not a single-case run.
The expected path collision is excluded. The `python` validation target
also runs telemetry. Unlike the other harnesses, the
[staged build](../scripts/parity/build-telemetry.sh) generates its
own variants from the [demo model](../example/python-otel/model/) and checks
helper bytes before testing. See [fixture parity](../docs/contributing/rust-parity.md)
for the historical references and reviewed differences.
