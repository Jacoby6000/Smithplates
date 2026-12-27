# Python template golden tests

The Rust CLI generates Python from each projected Smithy model and the
`plugins.smithplates` settings in `smithy-build.json`. The golden comparison
runs Ruff fixes and formatting before checking file contents against `expected/`.
See the [Python petstore](../../../example/python/) for a complete project.

## Run from the repository root

```bash
./scripts/run-template-golden-tests.sh 'python/http-*'
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./validate --target python
./validate --target python/db/sqlite
```

The first two commands compare output only. `python` also runs Ruff, mypy,
pytest and OpenTelemetry tests on fresh output. Database targets compare
all SQL cases, then run the selected dialect's harness on checked-in files.
PostgreSQL and telemetry tests require Docker. See [how to update goldens](../../README.md#compare-and-update-goldens)
and the [language harnesses](../../../language-test-harnesses/).

For `*-additional-templates-*` cases, [projection](../../../scripts/rust-parity/project.sh)
points `additionalTemplatesDirectory` at the matching
[external template fixture](../../../rust/generator/templates/external/).
`http-additional-templates-path-collision` must fail with
`Duplicate resolved output path` and write no files.

## SQL layout

```
templates/python/tests/<case-name>/
  smithy/smithy-files.smithy       # Smithy model for the case
  smithy-build.json                # plugins.smithplates.python.sql
  expected/
    db/migrations/postgres/        # golden versioned migration SQL (when dialect enabled)
    db/migrations/sqlite/
    src/generated/<smithy namespace>/models/*_models.py       # shared query models
    src/generated/<smithy namespace>/*_protocol.py            # shared Protocol interface
    src/generated/<smithy namespace>/sqlite/*_aiosqlite.py    # per-dialect implementation
    src/generated/<smithy namespace>/postgres/*_psycopg.py
    test/conftest.py
    test/<smithy namespace>/sqlite/test_*_derived_sql.py
    test/<smithy namespace>/postgres/test_*_derived_sql.py
```

The Python harness discovers dialects by `test_*_derived_sql.py` and runs
matching integration tests from the case root too. See [`conftest.py`](conftest.py)
for the shared PostgreSQL fixture.

## HTTP cases

HTTP cases use `@httpService` and `plugins.smithplates.python.http.server`
or `.client`, or both. For executable cases, put `test_*.py` and
`mypy-files.txt` at the case root. The harness runs Ruff on the generated
source and tests, mypy on the listed files and pytest on the tests.

| Case | What it validates |
|------|-------------------|
| `http-fastapi-auth-api` | Required, optional and public operations, credential priority and verifier failures |
| `http-fastapi-service-errors-api` | Service-level `@httpError`, `@httpProblem` RFC 9457 exceptions, `Unit` input |
| `http-fastapi-parameter-order-api` | Canonical route param order (header → path → query), `@timestampFormat` |
| `http-fastapi-resource-nested-api` | Resources, nested routes, document/member request bodies |
| `http-fastapi-resource-custom-operations-api` | `resource operations: [...]` on deeply nested resources (redirect + custom read) |
| `http-fastapi-body-unions-nested-api` | Tagged unions and nested structures in input/output bodies |
| `http-fastapi-mixed-input-bindings-api` | POST with `@httpHeader`, `@httpLabel`, and `@httpPayload` together |
| `http-fastapi-operation-errors-api` | Operation-level `@httpError` unions on protocol methods (no exceptions) |
| `http-fastapi-operation-httpproblem-errors-api` | Operation-level `@httpProblem` error unions |
| `http-fastapi-output-bindings-api` | Output `@httpPayload` flattening, `@httpHeader` redirects, `@httpProblem` implied Content-Type |
| `http-fastapi-string-alias-enum-imports-api` | String aliases, enum query defaults and nested-only route typing |
| `http-fastapi-httpx-combined-api` | Mixed payloads, defaultable documents, strict enums, nested constraints and shared HTTPX response models |
| `http-fastapi-httpx-payloads-api` | Signed JSON with header/query/label signatures, raw bytes and streaming uploads/downloads |
| `http-fastapi-routing-api` | Independent REST groups and native model, file range and stream responses |
| `http-httpx-mixed-input-bindings-api` | Sync httpx client with mixed input bindings |
| `http-httpx2-auth-client-api` | Sync and async credentials, anonymous access and failures before transport |
| `http-httpx2-client-api` | Async and sync HTTPX2 clients |
| `http-fastapi-websocket-api` | `@websocket` server routes, numeric label decoding, message defaults and client |
| `http-fastapi-websocket-path-params-api` | WebSocket URI path labels and inherited bearer auth |
| `http-nested-properties-api` | Smithy `@nestedProperties` body flattening with both async and sync clients |
| `http-union-list-member-api` | Unions and list members in HTTP models |
| `http-additional-templates-append` | Consumer `additionalTemplatesDirectory` append |
| `http-additional-templates-override` | Consumer deck `overrides` by bundled id |
| `http-additional-templates-external` | `enableExternalTemplates` filesystem templates |
| `http-additional-templates-path-collision` | Duplicate resolved output paths fail |

For example, [the combined fixture](http-fastapi-httpx-combined-api/expected/src/generated/)
places shared models in `example/`, server wiring and routes in
`example/warehouse_api/`, clients in `example/warehouse_api/client/` and
shared HTTP helpers in `smithplates/codegen/http/`.

## SQL cases (selection)

| Case | What it validates |
|------|-------------------|
| `sql-custom-uuid-alias-imports` | Deterministic custom `@sqlUuid` alias declarations and repository imports |
| `sql-uuid` | Native UUID arguments, named and generated keys, nullable references, JSON values and driver round trips |
| `sql-derived-crud-auto-managed-columns` | `@sqlAutoUuid` / timestamps / `@sqlAutoIncrement` insert omission |
| `sql-enums` | Smithy `enum` / `intEnum` DDL + models |
| `sql-self-referential-foreign-key` | Self-FK inline in `CREATE TABLE` |
| `sql-additional-templates-*` | Consumer SQL decks (append / override / external) |
| `sql-derive-*` | Per-derive-trait and join cardinality coverage |

### SQL JSON collections

`sql-json-model-collections` covers collection-only structure and union helpers,
map-only value model imports, nested map/list protocol annotations, and both
dialects' CRUD and transaction boundaries. Its [runtime tests](sql-json-model-collections/test_runtime_imports.py)
resolve type hints and round-trip nested values.

`sql-json-scalar-collections` covers timestamp, decimal, and blob list/map values,
nested collections, nullable columns, and SQLite/PostgreSQL CRUD. Its additional
runtime tests exercise exact decimal precision, arbitrary binary bytes, unusual
map keys, timezone offsets, and NULL/empty/nonempty collection transitions.
