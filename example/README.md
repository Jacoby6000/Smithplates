# Run the Petstore without installing Smithplates

The Python Petstore uses **checked-in** FastAPI routes and SQLite repositories.
You don't need Smithplates, Java, Rust or Docker for this test.

Use Bash 4+, [uv](https://docs.astral.sh/uv/getting-started/installation/)
and Python 3.12 with SQLite 3.35+. `uv` needs access to PyPI or a populated
cache. The test starts a server on `127.0.0.1` with a temporary database.

From the **repository root**, run:

```bash
./example/tests/run-tests.sh python python pet-crud-lifecycle
```

The test creates Comet, reads the pet, renames it and deletes it. The final
read must return **404**. Look for:

```text
PASS pet-crud-lifecycle

Summary  passed: 1  failed: 0  skipped: 0
```

If `uv` picks an older Python, run `export UV_PYTHON=3.12` and retry.
For failures before `Server ready`, [start the server directly](python/README.md#run-the-server)
to see startup errors. Otherwise, compare the failed step with its
[expected status and body](tests/cases/pet-crud-lifecycle.case.json).

## Follow an update

1. The [HTTP model](petstore-smithy-spec/petstore/api/api.smithy) binds
   `UpdatePet`'s ID to the path. `@nestedProperties` puts `UpdatePetBody`
   directly on the wire, without a `body` wrapper.
2. The generated route calls a [hand-written adapter](python/src/server/api_adapters.py)
   that implements the service protocol.
3. The [repository service](python/src/server/repository_service.py) maps
   API values to database arguments. The first pet attribute becomes
   `featured_attribute`.
4. The generated repository runs the update from the
   [SQL model](petstore-smithy-spec/petstore/db/database.smithy).

Edit mappings in `repository_service.py`. Changes to the HTTP or SQL
model require [regenerating the Petstore](petstore-smithy-spec/README.md#regenerate-the-petstore-examples).
To generate a smaller example, [start a new project](../docs/usage/getting-started.md).

## Choose an example

| Goal | Project |
| --- | --- |
| Follow a request from a generated route to a SQL repository | [Python Petstore](python/) |
| Use a fetch client against the same API | [TypeScript Petstore](typescript/) |
| Compare Smithplates with an independently generated asyncio client | [OpenAPI reference](openapi-reference-python/) |
| Trace a gateway, backend and SQLite read through a collector | [Python OpenTelemetry](python-otel/) |

The three Petstore projects share [Smithy inputs](petstore-smithy-spec/)
and [HTTP cases](tests/). The telemetry demo has its own model and build.

## Build tools

You need these tools only to regenerate or validate the examples.
Start with a clean working tree. The builder clears `build/smithy/` for
every selected project before generating the first one. It replaces generated
files and runs Ruff on Python's entire `tests/` directory. Edit
`smithy-build.json.template` to change the rendered `smithy-build.json`.

- Use Bash 4+, Git, Python 3 and JDK 17. The build checks Java Smithy CLI
  **1.71.0**. It uses `SMITHY_BIN`, then `smithy` on `PATH`, or `coursier`
  if neither is set up. A different installed version fails the check.
- The build uses Cargo with the [workspace toolchain](../rust/rust-toolchain.toml)
  and a C linker unless you set `SMITHPLATES_BIN` to an
  [installed CLI](../docs/usage/rust-install.md).
- Use `uv` for Python, `curl` for the first OpenAPI Generator download,
  and Node.js 22 with npm for TypeScript checks.

## Check all Petstore projects

From the repository root with the tools above and Docker running:

```bash
./validate --target examples
```

Validation builds the checkout's Rust CLI, regenerates the three Petstore
projects and runs their [validation scripts](scripts/). Expect
the Python and OpenAPI HTTP cases, database tests and TypeScript checks to
pass. The [TypeScript-to-Python cases](typescript/README.md#cross-implementation-tests)
and [telemetry demo](python-otel/) are separate runs. To regenerate without
testing, use the [Petstore build](petstore-smithy-spec/README.md#regenerate-the-petstore-examples).
