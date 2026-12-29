# Examples

Run the Petstore to see how an HTTP request reaches a SQL repository.
The checkout includes generated clients, server routes, migrations and tests.
You can try them without installing Smithplates or running a database server.

## Typical workflow

From the repository root, use Bash 4+, Python 3.12 and `uv`:

```bash
./example/tests/run-tests.sh python python pet-crud-lifecycle
```

The runner starts FastAPI with a separate SQLite database. It creates a pet,
reads it, updates it, deletes it and checks that the next read returns 404.
Look for `PASS pet-crud-lifecycle`. If the server never becomes ready, follow
the [Python server instructions](../../example/python/README.md#run-the-server)
to see startup errors. If a step fails, compare it with the
[request and expected response](../../example/tests/cases/pet-crud-lifecycle.case.json).

To check the HTTP and database layers separately, start at the repository root:

```bash
cd example/python
uv run pytest tests/test_api.py tests/test_websocket.py
uv run pytest tests/petstore/db/sqlite -m "integration and sqlite"
```

Both runs should report passing tests. For PostgreSQL, see the
[database test prerequisites](../../example/python/README.md#tests).

## Python petstore

Follow `UpdatePet` through the [Python application](../../example/python/):

1. The [HTTP model](../../example/petstore-smithy-spec/petstore/api/api.smithy)
   binds the pet ID to the path. `@nestedProperties` on the payload means
   the PUT body is `UpdatePetBody` itself, without a `body` wrapper.
2. A generated FastAPI route calls the hand-written
   [service adapter](../../example/python/src/server/api_adapters.py).
   The adapter implements the generated protocol.
3. The [repository service](../../example/python/src/server/repository_service.py)
   maps `petstore.api` values to `petstore.db` arguments. For example, the
   first API attribute becomes the database's `featured_attribute`.
4. The generated repository runs the update defined by the
   [SQL model](../../example/petstore-smithy-spec/petstore/db/database.smithy).
   The example app uses SQLite; the same build emits PostgreSQL code and DDL.

Copy that separation into a [combined SQL and HTTP project](integration.md).
Keep mappings and application startup outside generated directories. Change
your Smithy sources or language settings to change generated interfaces.

## TypeScript petstore client

The [TypeScript project](../../example/typescript/) selects `fetch` for the
same HTTP contract. It generates no server or repositories. Run the
[shared HTTP cases](../../example/tests/) against Python to compare its
response handling with HTTPX and the independent
[OpenAPI Generator client](../../example/openapi-reference-python/).

## Regenerate artifacts

Use the [example build tools](../../example/README.md#build-tools) and a clean
checkout. From the repository root, rebuild just the project you need:

```bash
./scripts/run-example-build.sh python
./example/tests/run-tests.sh python python pet-crud-lifecycle
```

The build replaces generated files. Review `git diff -- example/python` and
check that the case still passes. See [Petstore regeneration](../../example/petstore-smithy-spec/README.md#regenerate-the-petstore-examples)
for all three consumers and the installed CLI option. For your own project,
start with [installation](rust-install.md) and [running the CLI](rust-run.md).

## Feature coverage: examples vs golden tests

Use an example for application wiring. A golden fixture shows the exact files
expected from one set of inputs; its model may use test-only validation rules.

| Question | Where to look |
| --- | --- |
| How do generated IDs, joins, JSON columns and migrations work? | [Petstore schema](../../example/petstore-smithy-spec/) and [Python SQL cases](../../templates/python/tests/README.md#sql-cases-selection) |
| How do errors, HTTPX2, payloads and WebSockets differ? | [Python HTTP cases](../../templates/python/tests/README.md#http-cases), [WebSockets](http-plugin.md#websockets) and [TypeScript fetch and Axios cases](../../templates/typescript/tests/) |
| How does a trace cross services and reach SQLite? | [Two-service OpenTelemetry demo](../../example/python-otel/), separate from Petstore |
| How do I use Java entities or an async Rust client? | [JPA guide](java-jpa.md) and [entity fixture](../../templates/java/tests/sql-entities/); [reqwest guide](rust-http-client.md) and [catalog fixture](../../templates/rust/tests/) |
| How do I add an artifact? | [Custom template tutorial](custom-templates.md#tutorial-append-a-custom-artifact) and [Python deck fixtures](../../templates/python/tests/) |

To verify the [getting started](getting-started.md) examples instead of
Petstore, run `python3 scripts/rust-java/tutorials.py` from the repository
root. Use Java Smithy CLI 1.71.0 on a [full JDK 17](getting-started.md#1-use-the-released-plugin)
for the Scala plugin. Put that launcher on `PATH` as `smithy` or set
`SMITHY_BIN` to its absolute path. You also need a built
`rust/target/debug/smithplates` or `SMITHPLATES_BIN`, and `uv` with Python
3.12+. It checks SQLite CRUD and `GET /health` for both the historical
0.12.1 plugin and Rust CLI, then checks the custom SQL artifact. Look for
`PASS` for each check.
