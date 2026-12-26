# Getting started

Generate a SQLite repository, a FastAPI server or both from Smithy models.
Java Smithy assembles the models and passes a Smithy 2.0 JSON projection to
the Rust CLI. If you already have `model.json`, [run the CLI directly](rust-run.md#run-directly).

<a id="find-a-plugin-version"></a>

## Choose a build

The Rust generator in this checkout is unreleased. [Build it from source](rust-run.md#prepare-the-command-and-settings)
or [verify and unpack a trusted Linux archive](rust-install.md).
For the Scala plugin, see the [v0.12.1 guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/getting-started.md)
or [migrate an existing build](rust-migration.md).

<a id="1-add-the-plugin-dependency"></a>

## 1. Connect Java Smithy to the CLI

Use Java Smithy CLI 1.71.0 for this walkthrough. In your project, put the
executable at `tools/smithplates`, copy the matching `models/` directory
to `traits/`, and create a `model/` directory. Save this as `smithy-build.json`:

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::smithplates": {
      "command": ["./tools/smithplates", "--settings", "settings.json"]
    }
  }
}
```

## 2. Choose a path

Save a configuration below as `settings.json` beside `smithy-build.json`.
The top-level keys are output languages. To try both Python examples,
put `sql` and `http` under the same `python` key.

- Use [SQL quickstart](#sql-quickstart) when you want database schema, repositories, migration services, and generated DB tests.
- Use [HTTP quickstart](#http-quickstart) when you want FastAPI route wiring, service protocols, response helpers, and API models (add a `typescript` language entry for a fetch/axios client).
- Use both sections when the same consumer project generates SQL and HTTP artifacts. Keep the Smithy namespaces separate and bridge them in hand-written code.

## SQL quickstart

### Configure SQL generation

Enable one or more dialects for migration DDL and set output directories for generated repository artifacts:

```json
{
  "python": {
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

### Author a SQL model

Save this as `model/db.smithy`:

```smithy
$version: "2.0"

namespace example.db

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlDeriveDelete
use smithplates.codegen.sql#sqlDeriveInsert
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlDeriveUpdate
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlTable(name: "widgets")
structure Widget {
    @required
    @sqlPrimaryKey
    id: String

    name: String
}

@sqlDeriveInsert(targetTable: "example.db#Widget")
operation CreateWidget {
    input: DerivedStruct
    output: CreateWidgetOutput
}

structure CreateWidgetOutput {
    @required
    id: String
}

@sqlDeriveSelectOne(targetTable: "example.db#Widget")
operation GetWidget {
    input: DerivedStruct
    output: Widget
}

@sqlDeriveUpdate(targetTable: "example.db#Widget")
operation UpdateWidget {
    input: DerivedStruct
    output: UpdateWidgetOutput
}

structure UpdateWidgetOutput {
    @required
    updated: Boolean
}

@sqlDeriveDelete(targetTable: "example.db#Widget")
operation DeleteWidget {
    input: DerivedStruct
    output: DeleteWidgetOutput
}

structure DeleteWidgetOutput {
    @required
    deleted: Boolean
}

@sqlService
service WidgetRepository {
    version: "1"
    operations: [CreateWidget, GetWidget, UpdateWidget, DeleteWidget]
}
```

### SQL output

[Run the build](#run-smithy-build). Under `build/smithy/source/smithplates/` look for:

- a `v1_initial_schema.sql` migration file under `db/migrations/sqlite`;
- shared Python model and repository protocol files under `src/generated/example/db/`;
- a SQLite implementation, migration service, transaction helper, and generated pytest file under `src/generated/example/db/sqlite/` and `tests/example/db/sqlite/`.

### Minimal SQL wiring (Python)

Save this as `check_sql.py` in your project root. It applies the migration
to an in-memory SQLite database, then creates, reads, updates and deletes a
widget. Use Python 3.12+ with `aiosqlite` installed.

```python
import asyncio
from pathlib import Path

import aiosqlite
from generated.example.db.sqlite.sqlite_migrations import SqliteMigrationService
from generated.example.db.sqlite.widget_repository_aiosqlite import WidgetRepositoryAiosqliteService


async def main():
    migrations = Path("build/smithy/source/smithplates/db/migrations/sqlite")
    async with aiosqlite.connect(":memory:") as connection:
        await SqliteMigrationService(connection, migrations).migrate_all()
        repo = WidgetRepositoryAiosqliteService(connection)
        created = await repo.create_widget(id="w1", name="demo")
        row = await repo.get_widget(id=created.id)
        assert row is not None and row.name == "demo"

        result = await repo.update_widget(id=created.id, name="renamed")
        assert result.updated
        row = await repo.get_widget(id=created.id)
        assert row is not None and row.name == "renamed"

        removed = await repo.delete_widget(id=created.id)
        assert removed.deleted
        assert await repo.get_widget(id=created.id) is None


asyncio.run(main())
```

Run from the project root so the relative migration path resolves:

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_sql.py
```

Implement only what you need beyond derived methods: the generated `*_protocol.py` is the stable boundary for hand-written alternatives.

## HTTP quickstart

### Configure HTTP generation

Configure HTTP generation under the language entry. Omit `packageName` unless you need an exact import override — packages default from `rootNamespace` plus the Smithy namespace (see [Configuration](configuration.md)):

```json
{
  "python": {
    "http": {
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

### Author an HTTP model

Save this as `model/api.smithy`:

```smithy
$version: "2.0"

namespace example.api

use smithplates.codegen.http#httpService
use smithy.api#http
use smithy.api#readonly
use smithy.api#tags

@httpService
service WidgetApi {
    version: "1"
    operations: [HealthCheck]
}

@readonly
@tags(["system"])
@http(method: "GET", uri: "/health", code: 200)
operation HealthCheck {
    output: HealthCheckOutput
}

structure HealthCheckOutput {
    status: String
}
```

### HTTP output

[Run the build](#run-smithy-build). Under `src/generated/example/api/` you'll
find the shared Pydantic models. The `widget_api/` subdirectory contains
FastAPI wiring, route modules, service protocols, response helpers and the
HTTPX `client/` package.

### Minimal HTTP wiring (Python)

Save this as `check_http.py` in your project root. Use Python 3.12+,
FastAPI and HTTPX. The [tested environment](../../language-test-harnesses/python/uv.lock)
also installs HTTPX2 for `TestClient`. The request runs in process, so
you can check the response without starting a server.

```python
from fastapi import FastAPI
from fastapi.testclient import TestClient
from generated.example.api.health_check_output import HealthCheckOutput
from generated.example.api.widget_api.apis.system_api_base import SystemApiServiceProtocol
from generated.example.api.widget_api.app_factory import configure_services
from generated.example.api.widget_api.app_services import ApiServices


class SystemApi(SystemApiServiceProtocol):
    async def health_check(self) -> HealthCheckOutput:
        return HealthCheckOutput(status="ok")


app = FastAPI()
configure_services(app, ApiServices(system_api=SystemApi()))

with TestClient(app) as client:
    response = client.get("/health")
    assert response.status_code == 200
    assert response.json() == {"status": "ok"}
```

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_http.py
```

Exact factory / registry names follow your tags and deck; the [Python petstore](../../example/python/src/server/) shows a multi-route-group layout including WebSockets.

### TypeScript client quickstart

Use this `settings.json` for a Fetch client, or add `typescript` alongside
`python`. Set `httpLibrary` to `axios` to use axios.

```json
{
  "typescript": {
    "http": {
      "rootNamespace": "generated",
      "client": { "httpLibrary": "fetch" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

See [HTTP plugin](http-plugin.md) and [`example/typescript/`](../../example/typescript/) for the full client layout.

## Using SQL and HTTP together

When one project uses both SQL and HTTP codegen, keep the Smithy namespaces separate:

- SQL persistence namespace, for example `example.db`.
- HTTP wire-contract namespace, for example `example.api`.

Do not reuse SQL table shapes as HTTP request or response shapes. Generated repositories and generated HTTP routes should meet in hand-written application code that maps API models to DB models.

See [Configuration](configuration.md) for the full settings model and [Examples](examples.md) for the Python and TypeScript petstore references.

## Run `smithy build`

From the directory containing `smithy-build.json` and `settings.json`:

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

`smithplates` is the alias in `run::smithplates`. Use a clean output
directory for each build. The command can leave stale files in an existing
directory. Sync files only after a successful exit. The [Python petstore](../../example/python/)
commits generated reference output so changes are reviewable.

## Day-1 checklist

After the first successful `smithy build`:

1. **Sync generated output** from `build/smithy/source/smithplates/<outputs.sourceOutputDir>` (and `<outputs.testOutputDir>`) into the layout your app imports — or point tooling at the Smithy output tree directly ([Configuration — Generated output ownership](configuration.md#generated-output-ownership)).
2. **Python imports:** put the directory that contains the `generated` package on `PYTHONPATH` (petstore uses `src/` so `generated` resolves from `src/generated/`).
3. **Runtime deps:** dialect drivers (`aiosqlite` / `psycopg`), FastAPI + Uvicorn for the server, `httpx` for the Python client, and the `websockets` package when you use a generated Python WebSocket client.
4. **Typecheck:** for Postgres generated tests, add `<outputs.testOutputDir>/<smithy namespace path>/postgres/stubs` to `mypy_path` (bundled testcontainers stubs).
5. **Migrations:** run the generated migration service against your DB before calling repositories; only the initial `v1_*.sql` file is produced today ([Limitations](limitations.md#migrations)).
6. **Do not edit** files under the generated tree — implement protocols and adapters in hand-written modules instead.

## Common pitfalls

| Pitfall | What to do |
|---------|------------|
| Sharing one Smithy structure between HTTP and SQL | Keep `example.api` and `example.db` (or equivalent) namespaces separate; map in app code. |
| Editing generated sources | Treat them as build output; extend via protocols, adapters, or [custom templates](custom-templates.md). |
| Expecting incremental migration SQL from model diffs | The generated runner knows only the initial schema. [Manage later migrations separately](limitations.md#migrations). |
| Unknown keys in `settings.json` | Start with the language key and check spelling and casing against [Configuration](configuration.md). |
| Service filter matches nothing | Check spelling and namespace against the available services in the warning. The CLI fails if the entire run produces no files. |
| Path collision across `outputs` entries | Shared `once` artifacts with identical content are deduplicated silently; differing content at the same path fails. Use distinct `sourceOutputDir`/`testOutputDir` per entry or non-overlapping `services` filters. |
| OpenAPI export of `@websocket` operations | [OpenAPI staging](openapi.md) preserves `@websocket`; filter those operations if needed. |
| Forgetting to enable a dialect | Shared SQL models/protocols can emit without dialects; driver implementations and migration DDL need `sqlite.enable` / `postgres.enable`. |
| Custom `templateDirectory` without `outputs.json` | Every template root must ship a deck — see [Custom templates](custom-templates.md). |

## Next reading

- [Configuration](configuration.md) for all settings and output locations.
- [SQL plugin](sql-plugin.md) for SQL traits, generated repositories, migrations, and transactions.
- [HTTP plugin](http-plugin.md) for FastAPI/WebSocket output, Python and TypeScript clients, route groups, and problem details.
- [Examples](examples.md) for the Python and TypeScript reference projects.
- [Custom templates](rust-custom-templates.md) to append or replace bundled artifacts.
- [Rust HTTP clients](rust-http-client.md) for the async reqwest target.
