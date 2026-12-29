# Python Petstore: FastAPI, HTTPX and SQL

Run the checked-in server and call it with the generated HTTPX client.
Use Python 3.12 and `uv`. Run every block below from `example/python/`
unless it specifies the repository root.

## Run the server

```bash
uv sync --locked
PYTHONPATH=src uv run python -m server.app
```

Wait for Uvicorn to listen on `http://127.0.0.1:8080`. Startup applies
SQLite migrations and seeds a store and category. The default database is
`data/petstore.sqlite3`. Set `PETSTORE_DATABASE_PATH` to a new file before
starting to try a clean database. Stop the server with Ctrl-C.

## Client example

Leave the server running. In a second terminal in `example/python/`, run:

```bash
PYTHONPATH=src uv run python - <<'PY'
import asyncio
import httpx
from generated.petstore.api.petstore.client.client_registry import create_api_clients

async def main():
    async with httpx.AsyncClient() as transport:
        clients = create_api_clients(transport, base_url="http://127.0.0.1:8080")
        health = await clients.health_client.health_check()
        print(health.status)

asyncio.run(main())
PY
```

Expect `ok`. A refused connection means the server isn't listening on that
address. For `No module named 'generated'`, check the working directory and
`PYTHONPATH=src`; Python needs the parent of `generated/` on its import path.

## Layout

| Hand-written file | Responsibility |
| --- | --- |
| [smithy-build.json.template](smithy-build.json.template) | Select FastAPI, HTTPX, SQLite and PostgreSQL for the [shared model](../petstore-smithy-spec/) |
| [app.py](src/server/app.py) | Mount generated routes, attach services and install WebSocket handlers |
| [database.py](src/server/database.py) | Open SQLite, apply migrations and manage repository lifetimes |
| [api_adapters.py](src/server/api_adapters.py) | Implement the generated protocols and return API results or modeled errors |
| [repository_service.py](src/server/repository_service.py) | Translate wire values to database types and map joins back to responses |

For example, `GetPetRecord` joins category and store plus optional owner
and profile rows. `GetOrderRecord` returns multiple order lines. The API
and database do not have identical fields: the adapter stores the first pet
attribute as a JSON `featured_attribute` and returns `metadata=None`.
See [HTTP and SQL model separation](../../docs/usage/integration.md#http-and-sql-model-separation).

## Regenerate

With the [build tools](../README.md#build-tools), run:

```bash
./build-generated.sh
```

The build replaces `src/generated/` (API models, routes, clients, shared
`HttpProblem` and repository code) and `tests/petstore/`. It copies SQL
migrations into `db/migrations/` and the generated SQL fixtures into
`tests/conftest.py`. Keep HTTP fixtures in their own test modules. Ruff
fixes and formats both `src/generated/` and **all** of `tests/`; review
the diff before keeping changes.

## Tests

These checks manage their own application state. No running server is needed:

```bash
uv run pytest tests/test_codegen_sync.py tests/test_api.py tests/test_websocket.py
uv run pytest tests/petstore/db/sqlite -m "integration and sqlite"
```

Expect passing tests for fixture ownership, REST, `PetEvents` and SQLite.
For PostgreSQL, use Docker or set `SMITHPLATES_TEST_POSTGRES_DSN` to a
dedicated test server where the test role can create and drop databases:

```bash
uv run pytest tests/petstore/db/postgres -m "integration and postgres"
```

From the **repository root**, `./validate --target examples/python` rebuilds
the generator and both Python Petstore clients, runs lint and pytest, then
runs the [shared HTTP cases](../tests/) with HTTPX and the
[OpenAPI client](../openapi-reference-python/). Use Docker and the build
tools for that run.
