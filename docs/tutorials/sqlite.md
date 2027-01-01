# Use a generated Python repository with SQLite

Create a table in memory, then use a generated repository to change one
row. Expect `w1 created, read, renamed and deleted`. You don't need a
database server.

Complete the [project setup](../usage/getting-started.md) first. Stay in
`widget-demo/` beside `smithy-build.json` with `.venv` active. You'll
create `settings.json`, `model/db.smithy` and `check_sql.py`.

## Configure SQL generation

The generated SQL uses `RETURNING`. Check Python's SQLite version:

```sh
python -c 'import sqlite3; print(sqlite3.sqlite_version)'
```

You need **3.35 or newer**. If it's older, recreate `.venv` with a Python
build that includes a newer SQLite. The async driver won't upgrade SQLite.
Install the driver:

```sh
python -m pip install aiosqlite==0.22.1
```

Save **`settings.json`**.
`sqlite.enable` selects the driver implementation. `migrationLocation`
sets the directory for the SQL that creates the tables.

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

## Author a SQL model

Save **`model/db.smithy`**. `@sqlTable` maps `Widget` to `widgets`. The four
`@sqlDerive…` traits select the queries. `DerivedStruct` lets Smithplates
derive their inputs from the table and its primary key.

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

## Run `smithy build`

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

Smithy can report `0 artifacts` because the CLI writes the files.
Check that the build succeeded and the listing includes:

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

## Check the repository

Save **`check_sql.py`**. Apply the initial schema before
using the repository. Keep the same connection open for the whole check:
each `:memory:` connection starts with an empty database.

```python
import asyncio
from pathlib import Path

import aiosqlite
from generated.example.db.sqlite.sqlite_migrations import SqliteMigrationService
from generated.example.db.sqlite.widget_repository_aiosqlite import WidgetRepositoryAiosqliteService


async def main() -> None:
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

Expected output:

```text
w1 created, read, renamed and deleted
```

For `no such table: widgets`, check the `v1_initial_schema.sql` path
in the [build listing](#run-smithy-build). Run the migration and the
queries on the same connection.

## Change the data or schema

- **Data:** change `"demo"` and its assertion in `check_sql.py`. Rerun the
  Python command. Each run starts with an empty database.
- **Schema:** edit `Widget` in `model/db.smithy` and run
  `smithy build --projection source --plugin smithplates` again. Update
  `check_sql.py` for any changed arguments and rerun the Python command.
  The new `v1_initial_schema.sql` is a complete snapshot for an empty
  database. For an existing database, [plan an upgrade](../usage/sql/migrations.md).

Next, [generate a README for this repository](../usage/custom-templates.md#tutorial-append-a-custom-artifact)
or [connect the repository to an HTTP route](../usage/integration.md).
