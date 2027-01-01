# Run generated code

Choose the input tree first. The dialect filters run checked-in Python
files. Full language targets stage new output and run the
[harnesses](../../language-test-harnesses/) against it.

## Run

From the repository root, with the [target tools](../../CONTRIBUTING.md#tools-by-target):

| Change | Command | What executes |
| --- | --- | --- |
| SQLite only | `./validate --target python/db/sqlite` | SQLite tests in tracked `expected/` trees |
| PostgreSQL only | `./validate --target python/db/postgres` | PostgreSQL tests in those trees |
| Both dialects | `./validate --target python/db` | Both sets of tracked tests |
| Python repositories, routes or clients | `./validate --target python` | Fresh Python SQL and HTTP output, plus separate telemetry builds |
| TypeScript clients | `./validate --target typescript` | Fresh fetch, axios and WebSocket clients |
| Rust client | `./validate --target rust` | Fresh reqwest module and loopback tests |
| Shared planning or helpers | `./validate --target templates` | All languages, including Java, and telemetry |

Every database target first compares **all** `python/sql-*` cases. A
failure in another dialect can stop the run before pytest starts.

### Java entities only

There is no `--target java`. Compare the Java fixtures:

```bash
./scripts/run-template-golden-tests.sh 'java/*'
```

After a successful comparison, set `REPORT` to the directory printed after
`Report:`. Run the harness on that output:

```bash
./scripts/parity/run-harnesses.sh "$REPORT" java
```

The same [runner](../../scripts/parity/run-harnesses.sh) accepts a
complete report for any selected language. A single Python case is not a
Python report. Each suite gets an isolated tree under
`rust/target/rust-parity/` and a `Harness:` path. Look for `PASS` per task
and open `logs/` there on failure. If staging fails, check for missing cases
or untracked harness inputs before debugging the generated code.

## Coverage

### Database behavior

[Lifecycle selection](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_support/lifecycle.rs)
needs a compatible insert and select-one pair. For a new fixture, look for
`test_*_derived_sql.py` under `expected/test/<namespace>/<dialect>/` and
check that pytest ran it. Render-only cases can pass comparison without
testing migrations, commit or rollback.

SQLite runs in memory. The [PostgreSQL fixture](../../templates/python/src/db/tests/conftest.py)
creates and drops a disposable database. The isolated runner clears
`SMITHPLATES_TEST_POSTGRES_DSN`, so it uses Docker (`postgres:16-alpine`).
For a direct dialect run with that variable set, use a test server with
permission to create and drop databases. Keep HTTP setup out of the
generator-owned root `conftest.py` copied into the Python example.
Run the [PostgreSQL isolation probe](../../language-test-harnesses/python/README.md#check-postgresql-isolation)
to check concurrent setup and teardown after success and failure.

### Java mappings

The [Java harness](../../language-test-harnesses/java/run-tests.sh) compiles
with `javac --release 17`, warnings as errors and Jakarta Persistence 3.2.
[Check.java](../../language-test-harnesses/java/Check.java) exercises
annotations, callbacks, converters and composite IDs. It does not run a
persistence provider or verify JDBC storage.

### Python HTTP and telemetry

Put ordinary runtime tests beside a fixture's `smithy-build.json`. Use
`fresh/test_*.py` for behavior absent from the pinned files. The isolated
runner moves those tests beside the regular tests after staging output.

For instrumentation alone, run `./language-test-harnesses/python-otel/run-tests.sh`
with the Python and example build tools. Check that provider telemetry helpers
stay byte-identical across enabled targets and match both mirrors
([HTTP](../../templates/python/src/http/telemetry/) and [SQL](../../templates/python/src/db/telemetry/)). Pass signal flags at call sites,
not in shared helpers. The harness generates its own variants for
API-only use, both signals, HTTPX2, metrics only and traces only. The
[strict mypy test](../../language-test-harnesses/python-otel/tests/test_client_mypy.py)
checks REST and WebSocket packages with and without telemetry, under the
same lock, for both libraries and all three modes. Check request isolation,
socket cleanup and SQL outcomes against the [instrument catalog](../usage/python-opentelemetry.md).

### Client transports

The [TypeScript harness](../../language-test-harnesses/typescript/) uses
controlled transports. Use [Petstore scenarios](testing.md#example-tests)
for a real server. The [Rust harness](rust-http-client.md#tests) sends
requests to a local Tokio server and checks the wire data and typed errors.
