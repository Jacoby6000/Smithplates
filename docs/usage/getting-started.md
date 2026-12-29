# Getting started

Use the [prebuilt Smithplates CLI preview](rust-install.md) on x86-64 Linux
with glibc. [Set up an empty project](#choose-a-build), then choose one result:

- [HTTP](#http-quickstart): get `200 {"status": "ok"}` from a FastAPI route.
- [SQL](#sql-quickstart): create, read, rename and delete a widget in SQLite.

Java Smithy turns your `.smithy` files into JSON. Smithplates reads that
JSON and generates Python code. You'll run a small Python program to check
the result. You don't need Rust, a running server or a database installation.

<a id="find-a-plugin-version"></a>

## Choose a build

Install [Java Smithy CLI 1.71.0](https://github.com/smithy-lang/smithy/releases/tag/1.71.0).
The [installation guide](https://smithy.io/2.0/guides/smithy-cli/cli_installation.html)
tracks the latest release. Use `1.71.0` in both the download and signature
verification URLs. For Scala 0.12.1, keep the extracted CLI directory
and follow the [full JDK setup](#1-use-the-released-plugin) below.
You also need a POSIX shell, Python 3.12+ with `venv`
and `pip`, and access to the Python packages below or a populated cache.

```sh
smithy --version
python3 --version
```

Check for `1.71.0` and Python 3.12 or newer.

### Create the project

Create a project directory and stay in it for the rest of the tutorial.
Use a different directory name if you try the second example later.

```sh
mkdir widget-demo
cd widget-demo
mkdir model
python3 -m venv .venv
. .venv/bin/activate
```

Use the CLI setup below. If you're maintaining a build pinned to the
**historical Scala plugin 0.12.1** from Maven Central, skip to
[its separate setup](#1-use-the-released-plugin).

### 1. Connect Java Smithy to the CLI

[Verify and unpack the preview archive](rust-install.md#verify-and-unpack)
using `widget-demo` as your project root. Stop after installing the
executable and its matching trait definitions. Check both before continuing:

```sh
./tools/smithplates --version
ls traits/
```

The version should match the archive. `traits/` should contain five
`.smithy` files directly inside it. If `traits/` exists but is empty,
run `cp "download/$dist/models/"*.smithy traits/` in the installation shell.

Save this as `smithy-build.json` in `widget-demo`. `sources` points to
your model. `imports` tells Smithy where to find the traits you use in
that model. `run::smithplates` names the command Smithy will run.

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

Follow either [HTTP](#http-quickstart) or [SQL](#sql-quickstart). For the
preview, save the example's entire settings object as `settings.json`
beside `smithy-build.json`. For Scala 0.12.1, put it
[inline](#1-use-the-released-plugin).

## HTTP quickstart

### Configure HTTP generation

After [setup](#choose-a-build), install FastAPI, HTTPX for the generated
client and HTTPX2 for FastAPI's `TestClient`:

```sh
python -m pip install fastapi==0.141.1 httpx==0.29.0 httpx2==2.9.1
```

Save this as `settings.json` ([inline for 0.12.1](#1-use-the-released-plugin)).
`sourceOutputDir` puts the Python package `generated` under `src/`.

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

Save this as `model/api.smithy`. `@httpService` selects the service,
`@http` assigns the route and `@tags(["system"])` puts the operation
in the `system` route group.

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

### Run `smithy build`

Run these commands from the directory containing `smithy-build.json`:

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

`--plugin smithplates` selects the `run::smithplates` alias in the preview
or the plugin name in 0.12.1. Smithy can report zero artifacts when an
external command writes the files. Check the exit status and file listing.

### HTTP output

Look for these files. The `system_api_base.py` protocol describes the
methods you implement. The generated code in `system_api.py` calls them.

```text
build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_factory.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_services.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api_base.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/client/system_client.py
```

### Minimal HTTP wiring (Python)

Save `check_http.py` beside `smithy-build.json`. Implement `health_check`
and pass your implementation to `configure_services`. `TestClient` sends
the request directly to the app in this process.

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
    print("GET /health:", response.status_code, response.json()["status"])
```

Put the **parent** of `generated/` on the Python import path:

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_http.py
```

Expect `GET /health: 200 ok`. To change the response, edit `SystemApi`
and the expected status string in `check_http.py`. To change what
Smithplates generates, [add a file listing the operations](rust-custom-templates.md#add-a-file).

### TypeScript client quickstart

Keep `model/api.smithy`. Use these settings for a Fetch client, or add the
`typescript` key alongside `python` to keep the server. Select `axios`
instead of `fetch` for an Axios client.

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

[Build again](#run-smithy-build) and look under
`build/smithy/source/smithplates/src/generated/example/api/` for `.ts`
files. See the [TypeScript client example](../../example/typescript/).

## SQL quickstart

### Configure SQL generation

After [setup](#choose-a-build), install the async SQLite driver:

```sh
python -m pip install aiosqlite==0.22.1
```

Save this as `settings.json` ([inline for 0.12.1](#1-use-the-released-plugin)).
`sqlite.enable` selects the driver implementation. `migrationLocation`
tells Smithplates where to write the SQL that creates the tables.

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

Save this as `model/db.smithy`. `@sqlTable` maps `Widget` to `widgets`.
The four `@sqlDerive…` traits tell Smithplates which queries to generate.
`DerivedStruct` lets Smithplates derive the inputs from the table and its
primary key.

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

Run the build from the directory containing `smithy-build.json`:

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

Look for the initial schema, models, repository protocol, SQLite helpers,
driver implementation and tests:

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

Save `check_sql.py` beside `smithy-build.json`. Apply the migration before
using the repository. Keep the same connection open for the whole check:
each `:memory:` connection starts with an empty database.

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
        print(created.id, "created, read, renamed and deleted")


asyncio.run(main())
```

Run from the project root so Python finds the migration directory:

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_sql.py
```

Expect `w1 created, read, renamed and deleted`. You can rerun the check
with a fresh database each time. Next, [generate a README for this
repository](custom-templates.md#tutorial-append-a-custom-artifact).

## Common pitfalls

| Symptom | What to check |
| --- | --- |
| Smithy can't resolve `httpService` or `sqlTable` | Check `imports` and the five files in `traits/`. Load the traits only once. |
| Unknown settings key | Start `settings.json` with the language key. Remove any `plugins` or `smithplates` wrapper. Check [spelling and case](configuration.md). |
| Zero artifacts or unexpected old files | Check the [build exit status and listing](#run-smithy-build). Use a fresh output directory after changing targets. |
| No matching service | Compare the full `namespace#ServiceName` in your `services` filter with the names in the warning. An ordinary run with no files fails. |
| `No module named 'generated'` | Run from the project root with the `PYTHONPATH` above. For a missing driver or FastAPI, reactivate `.venv` and repeat the install. |
| Missing SQLite implementation or `no such table: widgets` | Enable SQLite, check the path to `v1_initial_schema.sql` and run `migrate_all()` before the first query. |
| Later SQL files are skipped | For a new database, configure [ordered migrations](sql-plugin.md#ordered-migrations). |
| Two outputs write the same file | Use separate output roots or disjoint service filters. See [collision rules](custom-templates.md#overrides). |
| Missing `outputs.json` | Check the [template directory](custom-templates.md#output-deck-outputsjson) relative to the project root. |
| WebSocket operations appear in an export | [OpenAPI staging](openapi.md) preserves `@websocket`. Filter those operations if needed. |

## Using SQL and HTTP together

Put both models in `model/` and both `sql` and `http` under one `python`
key. Keep `example.api` wire types separate from `example.db` table types.
Map between them in your service implementation. See the
[Python petstore](../../example/python/src/server/) for a working application.

## Day-1 checklist

- Keep your implementations outside the generated tree. Point tooling at
  [the build output](configuration.md#generated-output-ownership) or sync
  source and test files into directories reserved for generation.
- Install the drivers and clients you select. A deployed FastAPI app also
  needs an ASGI server such as Uvicorn. Python WebSocket clients need `websockets`.
- For generated PostgreSQL tests, add
  `<testOutputDir>/<smithy namespace path>/postgres/stubs` to `mypy_path`.

## Next reading

- [Configuration](configuration.md) and [running the CLI directly](rust-run.md#run-directly)
  for existing builds and projected JSON models.
- [HTTP](http-plugin.md), [Rust clients](rust-http-client.md) and
  [SQL](sql-plugin.md) for supported operations and runtime options.
- [Examples](examples.md) for projects you can run and adapt.

<a id="1-add-the-plugin-dependency"></a>

## 1. Use the released plugin

**Historical Scala 0.12.1 only.** Run Smithy on a full JDK 17. The Linux
CLI archive's bundled runtime lacks `sun.misc.Unsafe`, which Scala uses at
startup. Setting `JAVA_HOME` alone won't change the archive's launcher.

After [creating the project](#create-the-project), put the full JDK's
`java` on `PATH`. Set `SMITHY_HOME` to the absolute path of the extracted
`smithy-cli-linux-x86_64` directory containing `lib/`. In the project root,
use its JARs with the full JDK for this shell:

```sh
java -version
export SMITHY_HOME
mkdir .smithy-bin
cat > .smithy-bin/smithy <<'SH'
#!/bin/sh
exec java -cp "${SMITHY_HOME:?Set SMITHY_HOME}/lib/*" software.amazon.smithy.cli.SmithyCli "$@"
SH
chmod +x .smithy-bin/smithy
export PATH="$PWD/.smithy-bin:$PATH"
smithy --version
```

Check for Java 17 and Smithy `1.71.0`. Stay in this shell.
Save this alternative `smithy-build.json`. Java Smithy resolves the plugin
and traits from Maven Central or its local cache. Skip `tools/`, `traits/`
and `settings.json`.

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

Choose [HTTP](#http-quickstart) or [SQL](#sql-quickstart). Replace **only**
the empty `{}` after `"smithplates":` with the complete settings object,
including its braces. Then follow the model, build and Python steps.
Use the [0.12.1 docs](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
for other settings or [migrate to the CLI](rust-migration.md) before
trying the checked templates.
