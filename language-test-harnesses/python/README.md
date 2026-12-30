# Run the Python fixture harness

Choose the input tree first. Run all commands from the repository root.
Use Bash 4+, Git, Python 3.12 and `uv`. Validation also needs the
[golden comparison tools](../../templates/README.md#compare-and-update-goldens).

| Command | What runs |
| --- | --- |
| `./validate --target python` | Fresh SQL and HTTP output, plus a separate OpenTelemetry build. Requires Docker. |
| `./validate --target python/db/sqlite` | All SQL comparisons, SQLite lint and tests on checked-in output. No Docker. |
| `./validate --target python/db/postgres` | All SQL comparisons, PostgreSQL lint and tests on checked-in output. Requires Docker. |
| `./validate --target python/db` | Same SQL comparison, both dialects on checked-in output. |

Use the full Python target for generator changes. The [staging runner](../../scripts/parity/run-harnesses.sh)
also copies `fresh/test_*.py` into the case root for APIs absent from the
historical fixtures. A direct harness run won't exercise those tests.

## Run one checked-in case

For a quick SQLite check without generation or Docker:

```bash
fixture="$PWD/templates/python/tests/sql-derived-crud-auto-managed-columns/expected"
PYTHONPATH="$fixture/src" ./language-test-harnesses/python/run-tests.sh \
  -m 'integration and sqlite' "$fixture/test/example/sqlite"
```

Expect passing lifecycle, commit and rollback tests. Supplying pytest
arguments bypasses discovery. Use absolute paths because the script changes
to `language-test-harnesses/python/` for `uv sync`. For `ModuleNotFoundError`,
check that `PYTHONPATH` points to this case's `expected/src`, not `src/generated`
or another case's modules. Each invocation creates a private pytest
`--basetemp` and removes it on success or failure.

## Linters (`run-linters.sh`)

```bash
./language-test-harnesses/python/run-linters.sh
```

This checks existing fixtures without regenerating. [Common helpers](lib/common.sh)
isolate imports per case and dialect for `mypy --strict --explicit-package-bases`.
Ruff then runs one lint check and one format check over the selected files.
Both tools use the [harness configuration](pyproject.toml).
SQL checks include applicable dialect and case stubs on `MYPYPATH`. For
HTTP, Ruff checks generated source and root tests; `mypy-files.txt` lists
the files to type-check relative to the case directory.

## Tests (`run-tests.sh`)

To run all discovered tests directly, first build the CLI for migration
tests. Use a running Docker daemon with access to `postgres:16-alpine`.

```bash
(cd rust && cargo build --locked --bin smithplates --target-dir target)
./language-test-harnesses/python/run-tests.sh
```

- SQL discovery requires `expected/test/<namespace>/<dialect>/test_*_derived_sql.py`.
  An `unsupported.md` under the generated dialect directory skips that
  variant. Pytest selects `integration and <dialect>` in the generated
  suite and case-root tests.
- Generated `test/conftest.py` owns the disposable PostgreSQL database.
  The [shared fixture](../../templates/python/tests/conftest.py) provides
  module-scoped containers for case tests. The fresh runner clears
  `SMITHPLATES_TEST_POSTGRES_DSN`; a configured server doesn't replace
  Docker for the full suite.
- HTTP discovery requires `http-*/mypy-files.txt`. Pytest runs the case's
  `test_*.py` files with that case's generated package on `PYTHONPATH`.

Look for the `==> pytest` case and dialect before a failure. If a case
never appears, check its discovery files in the [Python fixtures](../../templates/python/tests/).
For fresh runs, inspect the [harness logs](../README.md#inspect-a-run).

## Check PostgreSQL isolation

Use a trusted, successful comparison `REPORT` that includes `python/sql-uuid`.
The Docker CLI and Testcontainers must use the same daemon.

```bash
uv run --locked --project language-test-harnesses/python \
  python scripts/tests/postgres.py "$REPORT"
```

The [probe](../../scripts/tests/postgres.py) runs the tracked and freshly
generated fixtures in two concurrent pytest processes. One test succeeds;
the other fails deliberately after committing a row. Each process gets a
separate server. The probe checks distinct database names, clean tables and
container removal by Testcontainers session ID.

It repeats with disposable servers supplied through
`SMITHPLATES_TEST_POSTGRES_DSN`, ignoring any inherited value. It checks
that each original database and sentinel table survive and the temporary
database is dropped. Expect four `PASS` lines with pytest setup times.
The injected failure must be the only failure, with no setup or teardown
errors. To check the probe's verdict without Docker, run:

```bash
uv run --locked --project language-test-harnesses/python \
  pytest scripts/tests/test_postgres.py
```

### Startup cost

The [two-suite replay](../../docs/contributing/rust-parity.md#choosing-the-suite-limit)
overlapped 8.0 seconds of Python and telemetry PostgreSQL startup. Each
suite kept its fixtures, generated database creation and teardown. The
runner leaves image selection and retrieval to Testcontainers.

| Local sample | PostgreSQL starts / stops | Startup | Teardown | Readiness queries |
| --- | ---: | ---: | ---: | ---: |
| Fresh suites, serial | 22 / 22 | 127.1 s | 70.9 s | 91 |
| Fresh suites, two workers | 22 / 22 | 117.1 s | 73.3 s | 88 |
| Tracked SQL, default polling | 18 / 18 | 88.6 s | 52.3 s | 67 |
| Tracked SQL, 500 ms polling | 18 / 18 | 100.3 s | 65.6 s | 110 |

These are sums of timed `PostgresContainer.start()` and `stop()` calls
with the image cached. Startup includes any Testcontainers reaper setup.
The full runs each started 19 Python and three telemetry containers. Both
tracked runs passed 49 SQLite and 50 PostgreSQL tests. Halving the polling
interval while keeping the timeout at 120 seconds increased Docker exec
calls on this shared host. Keep the locked libraries' default polling.
