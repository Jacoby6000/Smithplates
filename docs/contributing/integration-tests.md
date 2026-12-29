# Integration tests

Use the [language harnesses](../../language-test-harnesses/) to execute code
produced by the Rust generator. [Golden comparisons](testing.md#golden-render-tests)
check the file set and contents separately.

## Run

From the repository root:

```bash
./validate --target python/db/sqlite
./validate --target python/db/postgres
./validate --target templates
```

The database targets compare all Python SQL fixtures, then run the selected
dialect against the checked-in `expected/` trees. The full `templates` target
stages fresh comparison output under `rust/target/rust-parity/` and runs the
language harnesses there. Check `logs/` in the printed harness directory.
To reuse a complete report for one language, see
[running the generated output](rust-parity.md#execute-the-rust-generators-output).

## Coverage

- **SQL:** generated pytest suites apply migrations and exercise derived
  repositories, including commit and rollback. [Lifecycle selection](../../rust/generator/src/sql_support/lifecycle.rs)
  requires an insert and a select-one operation. A render-only fixture may
  have no generated tests. SQLite runs in memory. The full Python harness
  clears `SMITHPLATES_TEST_POSTGRES_DSN` and starts `postgres:16-alpine`
  with Docker. The [generated root fixture](../../templates/python/src/db/tests/conftest.py)
  creates and drops a disposable database. Keep application-specific HTTP
  setup in the example test modules.
- **Python HTTP:** case-level tests exercise FastAPI routes and clients.
  The separate telemetry harness generates its own variants for API-only,
  both signals, HTTPX2, metrics-only and traces-only checks. Its
  [strict mypy test](../../language-test-harnesses/python-otel/tests/test_client_mypy.py)
  compares complete REST-only and WebSocket client packages against disabled
  output under the same telemetry lock. It covers HTTPX and HTTPX2 in
  `async`, `sync` and `both` modes. Verify request isolation, WebSocket
  cleanup and SQL outcomes against the
  [instrument catalog](../usage/python-opentelemetry.md).
- **TypeScript:** the harness type-checks all four clients and runs fetch,
  Axios and WebSocket tests with controlled transports. Use
  [example tests](testing.md#example-tests) for Petstore scenarios.
- **Rust:** the [reqwest harness](rust-http-client.md) tests the generated
  module against a local Tokio server.

See [v0.12.1 integration tests](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/integration-tests.md)
for the previous database test suites.
