# Getting started

Generate a [SQLite repository](#sql-quickstart) or a [FastAPI server](#http-quickstart)
from a Smithy model and run a Python check against the generated files.
Each example works independently with either generator.

<a id="find-a-plugin-version"></a>

## Choose a build

Use [Java Smithy CLI](https://smithy.io/2.0/guides/smithy-cli/index.html)
1.71.0, Python 3.12+ with `venv` and `pip`, and a POSIX shell. Start in an
empty directory for each example. Run all commands from that directory:

```sh
mkdir model
python3 -m venv .venv
. .venv/bin/activate
```

Choose **one** setup for `smithy-build.json`: the [released plugin](#1-use-the-released-plugin)
or the [Rust preview](#1-connect-java-smithy-to-the-cli).

<a id="1-add-the-plugin-dependency"></a>

### 1. Use the released plugin

Java Smithy downloads the historical Scala plugin **0.12.1** and its traits
from Maven Central. No Smithplates checkout is required. Complete the
[project setup](#choose-a-build), then save this as `smithy-build.json`:

```json
{
  "version": "1.0",
  "sources": ["model"],
  "maven": {
    "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
    "repositories": [{"url": "https://repo.maven.apache.org/maven2"}]
  },
  "plugins": {
    "smithplates": {}
  }
}
```

In [step 2](#2-choose-a-path), replace **only** the empty `{}` after
`"smithplates":` with the entire settings object, including its outer braces.
The plugin reads settings inline. See the [0.12.1 reference](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
for version-specific options.

### 1. Connect Java Smithy to the CLI

**Rust preview:** this checkout uses the unreleased [Rust generator](../../rust/generator/Cargo.toml)
(crate version `0.1.0`). Pin the checkout revision when building from source.
The preview ships no JVM plugin.

After [project setup](#choose-a-build), [build the CLI from this checkout](rust-run.md#prepare-the-command-and-settings)
or [verify and unpack a trusted Linux archive](rust-install.md). Copy the
executable to `tools/smithplates` and its matching trait models to `traits/`.
Save this as `smithy-build.json`. Java Smithy assembles the model and sends
the projection to the CLI via `run::smithplates`.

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

In [step 2](#2-choose-a-path), save the entire settings object in
`settings.json` beside `smithy-build.json`. If you already have a projected
`model.json`, you can also [run the CLI directly](rust-run.md#run-directly).

## 2. Choose a path

- [SQL quickstart](#sql-quickstart): migrate an in-memory SQLite database and exercise a repository.
- [HTTP quickstart](#http-quickstart): implement a FastAPI route and test `GET /health` in process.

## SQL quickstart

### Configure SQL generation

After [setup](#choose-a-build), install the SQLite driver:

```sh
python -m pip install aiosqlite==0.22.1
```

Use this object as `plugins.smithplates` in `smithy-build.json` (0.12.1)
or as the contents of `settings.json` (Rust preview):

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

[Run the build](#run-smithy-build). Look for the migration, repository,
transaction helper and tests:

```text
build/smithy/source/smithplates/db/migrations/sqlite/v1_initial_schema.sql
build/smithy/source/smithplates/src/generated/example/db/models/widget_repository_models.py
build/smithy/source/smithplates/src/generated/example/db/widget_repository_protocol.py
build/smithy/source/smithplates/src/generated/example/db/sqlite/sqlite_migrations.py
build/smithy/source/smithplates/src/generated/example/db/sqlite/sqlite_transaction_run.py
build/smithy/source/smithplates/src/generated/example/db/sqlite/widget_repository_aiosqlite.py
build/smithy/source/smithplates/tests/conftest.py
build/smithy/source/smithplates/tests/example/db/sqlite/test_widget_repository_derived_sql.py
```

### Minimal SQL wiring (Python)

Save this as `check_sql.py` in your project root. It applies the migration
to an in-memory SQLite database, then creates, reads, updates and deletes a
widget.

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

The script exits silently on success. It checks that `w1` starts as `demo`,
changes to `renamed` and disappears after deletion.

## HTTP quickstart

### Configure HTTP generation

After [setup](#choose-a-build), install FastAPI, HTTPX for the generated
client and HTTPX2 for `TestClient`:

```sh
python -m pip install fastapi==0.141.1 httpx==0.29.0 httpx2==2.9.1
```

Use this object as `plugins.smithplates` in `smithy-build.json` (0.12.1)
or as the contents of `settings.json` (Rust preview):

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

[Run the build](#run-smithy-build). Look for these files among the generated
Pydantic models, FastAPI routes, service protocols and HTTPX client:

```text
build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_factory.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_services.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api_base.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/client/system_client.py
```

### Minimal HTTP wiring (Python)

Save this as `check_http.py` in your project root. The request runs in
process, so you can check the response without starting a server.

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

The script exits silently if `GET /health` returns HTTP 200 with
`{"status": "ok"}`. The [Python petstore](../../example/python/src/server/)
shows multiple route groups and WebSockets.

### TypeScript client quickstart

Use this settings object for a Fetch client, or add `typescript` alongside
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

To generate both examples together, put `sql` and `http` under the same
`python` key. Keep the Smithy namespaces separate:

- SQL persistence namespace, for example `example.db`.
- HTTP wire-contract namespace, for example `example.api`.

Do not reuse SQL table shapes as HTTP request or response shapes. Generated repositories and generated HTTP routes should meet in hand-written application code that maps API models to DB models.

See [Configuration](configuration.md) for the full settings model and [Examples](examples.md) for the Python and TypeScript petstore references.

## Run `smithy build`

After saving your settings and model, run these commands from the directory
containing `smithy-build.json`:

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

`smithplates` selects the released plugin or the Rust `run::smithplates`
alias. Java Smithy can report zero artifacts for `run::` even when the CLI
writes files. Check the listing against [SQL output](#sql-output) or
[HTTP output](#http-output), then run the Python check below that listing.
Use a clean output directory for each build. Stale files can survive a rerun.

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
