# Run the Smithplates examples

Run a request through a FastAPI route and a SQLite repository. The Petstore
includes generated code, so you can try it before installing Smithplates.
From the repository root with Bash 4+, Python 3.12 and `uv`, run:

```bash
./example/tests/run-tests.sh python python pet-crud-lifecycle
```

The runner starts FastAPI, creates a pet, reads it, updates it, deletes it
and checks that the next read returns 404. Expect `PASS pet-crud-lifecycle`
and `failed: 0`. If it fails before `Server ready`, [run the server
directly](python/README.md#run-the-server). Otherwise, compare the failing
response with the [expected result](tests/cases/pet-crud-lifecycle.case.json).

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

Use the same [separation in your application](../docs/usage/integration.md).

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

Regenerate only when you need new output. Start with a clean working tree:
the build replaces generated files, and the Python build runs Ruff on the
entire `tests/` directory. Edit `smithy-build.json.template`, not the
rendered `smithy-build.json` or files under `build/smithy/`.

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
projects and runs their [example harnesses](../example-harnesses/). Expect
the Python and OpenAPI HTTP cases, database tests and TypeScript checks to
pass. The [TypeScript-to-Python cases](typescript/README.md#cross-implementation-tests)
and [telemetry demo](python-otel/) are separate runs. To regenerate without
testing, use the [Petstore build](petstore-smithy-spec/README.md#regenerate-the-petstore-examples).
