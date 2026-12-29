# Python SQL and HTTP fixtures

Use a fixture to inspect the files generated for one Smithy model and one
configuration. For a running application, use the [Python Petstore](../../../example/python/).
For instrumented output, use the [separate telemetry build](../../../language-test-harnesses/).

## Run from the repository root

Use the [comparison tools](../../README.md#compare-and-update-goldens),
Python 3.12 and `uv`. Choose a case or quote a group pattern:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh 'python/http-*'
```

Look for `PASS` per case and zero failures. The CLI reads projected
`smithy/` sources and settings from `smithy-build.json`. The comparator
runs Ruff fixes and formatting before checking `expected/`. If it fails,
inspect `diff`, `stderr` and `format.log` under the printed `Report:` path.
Don't overwrite [pinned Scala references](../../../docs/contributing/rust-parity.md):
reviewed SQL union and HTTP typing changes are checked separately.

For runtime checks, `./validate --target python` uses fresh output and
requires Docker for PostgreSQL and telemetry. `./validate --target python/db/sqlite`
compares all SQL cases and runs SQLite checks on **checked-in** files
without Docker. See the [Python harness](../../../language-test-harnesses/python/)
for running just one test.

## SQL layout

Start with [sql-enums](sql-enums/). Its `plugins.smithplates.python.sql`
settings enable both dialects. Read paths relative to `expected/`:

| Path | Contents |
| --- | --- |
| `db/migrations/{sqlite,postgres}/` | Versioned schema SQL |
| `src/generated/example/` | Enum modules, `models/` dataclasses and repository protocols |
| `src/generated/example/{sqlite,postgres}/` | aiosqlite and psycopg implementations and migration services |
| `test/conftest.py` | Generated SQL fixtures |
| `test/example/{sqlite,postgres}/` | Derived integration suites and applicable type stubs |

The namespace comes from the model. The harness discovers dialects via
`test_*_derived_sql.py`. Put hand-written runtime assertions at the case
root, outside `expected/`, with `integration` and dialect markers. For
checks requiring APIs missing from the pin, use `fresh/test_*.py` as in
[the union tests](sql-json-model-collections/fresh/).

## SQL cases (selection)

| Start here | What to check |
| --- | --- |
| [Managed columns](sql-derived-crud-auto-managed-columns/) | Generated UUIDs, timestamps and auto-increment keys omitted from inserts |
| [UUIDs](sql-uuid/) and [custom aliases](sql-custom-uuid-alias-imports/) | Native values, nullable references, keys, driver round trips and imports |
| [Migration engine](sql-migration-engine/test_migrations.py) | Bootstrap, automatic additions, manual migration history and catalog drift |
| [Self-reference](sql-self-referential-foreign-key/) and [dependent table](sql-self-referential-foreign-key-with-dependent/) | Inline foreign keys and DDL ordering |
| `sql-derive-*` | Individual CRUD operations, optional joins, one-to-many, one-to-one and transitive joins |
| [Document](sql-document-json-column/) and [nested structures](sql-json-nested-structure-closure/) | JSON column types and transitively required models |

### SQL JSON collections

- [Model collections](sql-json-model-collections/test_runtime_imports.py)
  check structure and union helpers reachable only through lists or maps,
  nested annotations, imports and transaction boundaries.
- [Scalar collections](sql-json-scalar-collections/test_runtime_collections.py)
  round-trip timestamps with offsets, exact decimals, binary values, unusual
  keys and transitions between null, empty and populated collections.

## HTTP cases

Look under `plugins.smithplates.python.http` for `server`, `client` or
both. In the [combined case](http-fastapi-httpx-combined-api/),
`expected/src/generated/example/` holds the shared models. `warehouse_api/`
contains server wiring, `apis/` and `client/`. Shared helpers live under
`expected/src/generated/smithplates/codegen/http/`.

For an executable HTTP fixture, add `test_*.py` and `mypy-files.txt` at
the case root. The latter enables harness discovery and names the files
for strict mypy. A case without it still participates in golden comparison.

| Question | Fixtures |
| --- | --- |
| Which credentials win? | [FastAPI verifier](http-fastapi-auth-api/) and [HTTPX2 credentials](http-httpx2-auth-client-api/) |
| How do clients differ? | [HTTPX2 sync and async](http-httpx2-client-api/), [sync HTTPX mixed inputs](http-httpx-mixed-input-bindings-api/), [combined constraints and responses](http-fastapi-httpx-combined-api/) |
| How are errors represented? | [Service errors and Unit input](http-fastapi-service-errors-api/), [operation unions](http-fastapi-operation-errors-api/), [problem unions](http-fastapi-operation-httpproblem-errors-api/) |
| How are arguments ordered and decoded? | [Parameter order and timestamps](http-fastapi-parameter-order-api/), [mixed bindings](http-fastapi-mixed-input-bindings-api/), [aliases and enum defaults](http-fastapi-string-alias-enum-imports-api/) |
| What goes on the wire? | [Nested properties](http-nested-properties-api/), [body unions](http-fastapi-body-unions-nested-api/), [list members](http-union-list-member-api/), [signed and streaming payloads](http-fastapi-httpx-payloads-api/) |
| Where are routes and responses generated? | [Nested resources](http-fastapi-resource-nested-api/), [custom operations](http-fastapi-resource-custom-operations-api/), [routing and file responses](http-fastapi-routing-api/), [headers and redirects](http-fastapi-output-bindings-api/) |
| How do WebSockets handle labels and auth? | [Messages and defaults](http-fastapi-websocket-api/) and [handshake and path parameters](http-fastapi-websocket-path-params-api/) |

## Consumer decks

`http-additional-templates-*` and `sql-additional-templates-*` cover appends,
overrides by bundled ID and external templates. Projection preserves the
original settings in `scala-settings.json` and points `additionalTemplatesDirectory`
at the [ported templates](../../../rust/generator/templates/external/).
The [collision case](http-additional-templates-path-collision/) passes only
if generation exits nonzero, reports `Duplicate resolved output path` on
stderr and writes no files. It has no successful output to execute.
