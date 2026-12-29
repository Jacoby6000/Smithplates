# SQLite quickstart

Generate a migration and a Python repository. Use them to create, read,
rename and delete a widget in an in-memory SQLite database.

Start with the [shared setup](../usage/getting-started.md). Run the commands
beside `smithy-build.json` with `.venv` active.

## Configure SQL generation

The generated SQL uses `RETURNING`. Check that Python's SQLite version
is **3.35 or newer**, then install the async driver. Installing `aiosqlite`
won't upgrade SQLite.

```sh
python -c 'import sqlite3; print(sqlite3.sqlite_version)'
python -m pip install aiosqlite==0.22.1
```

Save `settings.json` ([inline for Scala 0.12.1](scala.md#1-use-the-released-plugin)).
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

Save `model/db.smithy`. `@sqlTable` maps `Widget` to `widgets`. The four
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

Smithy can report zero artifacts when an external command writes the files.
Check that the build succeeded and the listing includes the migration,
repository, SQLite helpers and tests:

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

## Minimal SQL wiring (Python)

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

Expect `w1 created, read, renamed and deleted`. Each run uses a fresh
database. If the check fails, see [troubleshooting](../usage/troubleshooting.md).

Next, [generate a README for this repository](../usage/custom-templates.md#tutorial-append-a-custom-artifact)
with the CLI preview or [integrate the generated files](../usage/regeneration.md).
