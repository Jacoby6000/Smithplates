# Initialize and upgrade a SQL database

For each [enabled dialect](../configuration.md#sql-settings), Smithplates
writes a full snapshot of the projected tables. It doesn't inspect your
database or apply the SQL. Choose who will track migrations **before** you
initialize a database.

| Starting point | What to apply |
| --- | --- |
| Empty database, one snapshot | [Apply `v1_initial_schema.sql`](#initialize-a-database). |
| Empty database, Python will manage revisions | [Enable ordered migrations](#ordered-migrations) before the first run. |
| Existing schema | [Generate a forward migration](#forward-migrations). Apply only pending revisions with the tool that owns its history. |

**Never apply a rebuilt snapshot and its delta to the same database.**
The snapshot already contains the changes. Keep deployed files outside
the [regenerated output](../regeneration.md).

## Initialize a database

With the [SQLite tutorial settings](../../tutorials/sqlite.md#configure-sql-generation),
review `db/migrations/sqlite/v1_initial_schema.sql` under the output root.
Look for `CREATE TABLE widgets`. SQLite declares foreign keys inline;
PostgreSQL adds them after creating enum types, tables and indexes.

**On an empty database**, apply the script with your database tool **or**
pass its directory to the default Python runner,
[`SqliteMigrationService`](../../tutorials/sqlite.md#minimal-sql-wiring-python)
or `PsycopgMigrationService`. Don't run both. For the Python runner,
call `await service.migrate_all()` and commit.
Check `_smithplates_migrations` for one row with `version = 'v1'`, a schema
hash and an application time. Later calls check drift but ignore additional
files. Don't replace the applied snapshot to add a column.

The default PostgreSQL runner checks columns and indexes only in
`public`. Changes in another schema can go undetected. For a new database
in a different schema, the [ordered runner](#ordered-migrations) checks
`current_schema()`. See [default runner limits](../support.md#migrations).

## Forward migrations

`python.sql.migrationDiff` compares two projected Smithy 2.0 JSON models.
Use the **deployed** projection as `schema/previous.json` and the proposed
one as `current.json`. Keep both outside `model/`. For builds with transforms,
save the [actual projection](../rust-run.md#run-directly) from each build.

### Add a nullable column to SQLite

Practice in a copy of the [SQLite tutorial](../../tutorials/sqlite.md)
project. Its model has no projection transforms. Before editing `model/db.smithy`,
save the starting model from the project root:

```sh
mkdir schema
smithy ast --no-config traits/*.smithy model > schema/previous.json
```

Add `label: String` after `name: String` in `structure Widget`. In
`settings.json`, merge the [revision 2 fragment](../configuration.md#forward-migration-settings)
into `python.sql`, keeping `sqlite` and `outputs`. Check
[`baselineStorage`](#identify-the-baseline-storage) and use a **new** `out/`
so a stale delta can't be mistaken for a new one.

```sh
smithy ast --no-config traits/*.smithy model > current.json
./tools/smithplates --settings settings.json --output out < current.json
cat out/upgrades/sqlite/v0000000002_model_diff.sql
```

After a successful build, expect this statement:

```sql
ALTER TABLE widgets ADD COLUMN label TEXT;
```

An unchanged schema produces no delta. If the change is unsafe, check the
dialect, table and reason before [supplying SQL](#manual-revisions).

### Apply only pending revisions

**Don't apply the new `v1_initial_schema.sql` to an existing database.**
It already includes `label`. Keep the original snapshot and applied files.

1. Review locks, [stored values](#check-stored-values) and deployment order.
   Back up the database. Rehearse the delta on a copy at revision 1.
2. Verify existing IDs and names. Existing rows should have `NULL` in
   `label`. Compare constraints with a fresh install. Update repository
   callers to pass the new argument, including `None` for a missing label.
3. Apply the reviewed delta with the migration tool that owns the history
   or the [ordered runner](#ordered-migrations) if you started with it.
   The default Python runner won't apply revision 2.
4. After deployment, save `current.json` as the next baseline and increment
   `version`. Use `current` when the deployed schema uses transitive UUID storage.

### Identify the baseline storage

The projection doesn't record the generator version. Inspect the deployed
DDL. Both modes validate the **new** model strictly.

| `baselineStorage` | How to interpret the old projection |
| --- | --- |
| `legacy` (default) | References inherit the immediate target's declared storage. `@sqlVarchar` precedes `@sqlUuid`; a UUID-marked reference to a text key uses text. |
| `current` | UUID storage follows the full foreign key chain. Other types still depend on the immediate target. |

For `Leaf.id` → `Middle.id` → UUID `Root.id`, choosing the wrong mode
can report `column type or enum changed` on `Leaf.id` even for identical
projections. Check the deployed type before writing a manual revision.
If SQLite limits `Leaf.id` to 32 characters via `@sqlVarchar(maxLength: 32)`
on `Middle.id`, rebuild it for 36-character UUIDs. PostgreSQL can't
reference `UUID` from `VARCHAR(32)`. If `Leaf.id` already stores UUIDs,
removing the conflicting length trait needs no delta.

### Decide whether to supply SQL

Smithplates matches absolute table IDs and member names. An unsafe diff
without a matching action fails before publication.

| Change | Action |
| --- | --- |
| Create tables with indexes and foreign keys, append nullable columns without foreign keys, add ordinary indexes | Review generated SQL. New unique indexes are automatic only on new tables or new nullable columns. |
| Remove, rename or reorder existing columns; add required columns or foreign keys to existing tables; make existing data unique | Supply a manual revision. |
| Change types, stored JSON shapes, enum values, nullability, generated values, keys or existing indexes | Review the diagnostic and supply SQL for unsafe changes. |

PostgreSQL creates each new string enum type once; SQLite uses checks.
Name columns in SQL: appended columns may differ in position from a fresh install.

### Check stored values

- **SQLite UUIDs:** check for invalid text and collisions after
  `str(uuid.UUID(text))`. Even valid uppercase or unhyphenated IDs can
  miss lookups because SQLite compares text literally. Resolve collisions,
  then normalize keys and all references together. Use SQL `NULL`, not
  `""`, for missing IDs. See [Petstore's `owner_id` conversion](../../../example/python/src/server/database.py).
- **PostgreSQL timestamps:** establish the zone used to write historical
  `TIMESTAMP` values before converting to `TIMESTAMPTZ`. Use the SQL
  fragment `USING occurred_at AT TIME ZONE 'UTC'` only for UTC data.
  Don't let the migration session choose the zone.
- **JSON:** handle existing null elements or map values before removing
  `@sparse`. Check [Python value mappings](repositories.md#python-json-value-mapping)
  against representative rows.

### Manual revisions

For `dropping or renaming a column risks data loss`, describe the change
explicitly. To rename `label` to `title`, use the revision 2 projection as
the baseline, set `migrationDiff.version` to `3` and rename the member.
Import `smithplates.codegen.sql#sqlManualMigration` and add this **Smithy
fragment** to the `example.db` namespace:

```smithy
@sqlManualMigration(
    version: 3
    tables: ["example.db#Widget"]
    sqlite: {up: "ALTER TABLE widgets RENAME COLUMN label TO title;"}
    postgres: {up: "ALTER TABLE widgets RENAME COLUMN label TO title;"}
)
structure RenameWidgetLabel {}
```

- Use one annotated structure for the revision. A dedicated structure
  survives table deletion. List **all** changed table IDs, including
  additions and removals. Keep historical annotations at their original
  versions. Don't reuse a version from the baseline.
- `up` replaces the **entire** script for that dialect, even automatic
  changes. Include dependent objects and backfills in order. Smithplates
  copies SQL verbatim and can't verify its effects. An omitted dialect
  still needs a safe automatic plan.
- Only for work already completed everywhere, substitute an action such as
  `postgres: {performed: "Renamed widgets.label to title."}`. This emits no
  file, updates no history and can't clear drift or replay the change on
  a fresh install. Reconcile history first.

Regenerate and rehearse as for [forward migrations](#forward-migrations).
For this rename, check that `SELECT id, title FROM widgets` returns the
same IDs and values as `SELECT id, label FROM widgets` did before the change.

## Ordered migrations

**Start with an empty SQLite database or empty PostgreSQL schema.** The
default runner's three-column history is incompatible. For an existing
installation, keep its deployment process or rehearse a data transfer to a
newly initialized database. Don't delete history to bypass the check.

1. Add the fragment `"migrationEngine": {"enabled": true}` under `python.sql`
   with a selected `@sqlService`, bundled templates and an enabled dialect.
   This replaces the runners at the same import paths without changing DDL.
   Keep `_migration_engine.py` beside the dialect packages in each namespace.
2. For each dialect, version the **original** `v1_initial_schema.sql` in a
   dedicated directory such as `migrations/sqlite/`. Append reviewed files
   such as `v0000000002_model_diff.sql`. Deploy the entire flat directory.
   Use trusted transactional UTF-8 SQL without transaction control,
   session changes or client commands.
3. Check `service.list_migration_files()` before applying. The runner
   takes top-level `.sql` files (extension case insensitive), initial
   snapshot first if present, then case-sensitive names with numeric digit
   runs (`v2` before `v10`), breaking ties by exact name. A missing directory
   or no SQL files stops migration.
4. Before serving requests, run `migrate_all()` on a dedicated idle connection
   with default tuple rows. To apply one file, use `migrate_next()`. It
   returns `True` after applying a file or `False` when current.

These **Python fragments** assume the [generated package](repositories.md)
for `example.db`, an open `db` in an async function and a working directory
containing `migrations/`.

**SQLite:** use `aiosqlite>=0.22` and SQLite 3.33+ for the runner. It uses
`main`, temporarily enables foreign keys and installs an authorizer. Don't
use a connection with another authorizer.

```python
from pathlib import Path
from generated.example.db.sqlite.sqlite_migrations import SqliteMigrationService

service = SqliteMigrationService(db, Path("migrations/sqlite"))
await service.migrate_all()
```

**PostgreSQL:** use Psycopg 3 and PL/pgSQL. Keep all DDL in `current_schema()`.
The runner fixes transaction settings, including UTC and ISO/MDY dates,
to keep the catalog representation stable.

```python
from pathlib import Path
from generated.example.db.postgres.psycopg_migrations import PsycopgMigrationService

service = PsycopgMigrationService(db, Path("migrations/postgres"))
await service.migrate_all()
```

### Check history and recover from failure

Each step locks out other runners, verifies the applied file sequence and
checks the live schema against the last hash, even when current. A script
and its history row commit together. Inspect the result:

```sql
SELECT position, version, file_hash, schema_hash, applied_at
FROM _smithplates_migrations ORDER BY position;
```

Expect one row per applied file, with its filename as `version` and the
SHA-256 of its original bytes as `file_hash`. With the first two files,
a fresh database gets two rows; one at revision 1 gains only the second.

- **Script failure:** earlier files stay committed. Fix only the pending
  script and retry. If a committed change damaged data, stop and recover
  from backup or prepare a reviewed corrective revision.
- **History mismatch or drift (`ValueError`):** restore missing, edited or
  reordered files exactly, or investigate and reverse unintended DDL before
  retrying. Restrict history writes and prevent concurrent manual DDL.
- **Verify separately:** the hash checks sorted catalog records excluding
  history. SQLite checks stored table, index, view and trigger SQL.
  PostgreSQL also checks partitions, columns, defaults, constraints,
  sequence definitions and ownership, and enum labels. Check row data,
  sequence values, grants and function bodies yourself. Rehearse database
  upgrades on a copy because catalog text can change.
