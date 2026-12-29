# Generate SQL schemas and Python repositories

Use the [unreleased Rust preview](rust-run.md) to generate SQLite or PostgreSQL
DDL from `@sqlTable` structures. Add `@sqlService` operations for async
Python repositories. For a first working database, follow the [SQLite quickstart](getting-started.md#sql-quickstart).
For Java, see [Jakarta Persistence entities](java-jpa.md).

If you use the [v0.12.1 Scala plugin](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/sql-plugin.md),
follow its versioned instructions. The preview changes UUID strings to
`uuid.UUID` objects and adds forward diffs and ordered runners. Check
stored IDs before [switching generators](rust-migration.md).

- [Choose outputs](#configuration) · [Model tables](#model-tables-and-keys) · [Choose a query](#choose-a-repository-query)
- [Map UUIDs](#python-uuid-values) · [Read JSON](#python-json-value-mapping) · [Group calls](#group-calls-in-one-transaction)
- [Initialize a database](#initialize-a-database) · [Generate upgrades](#forward-migrations) · [Run upgrades](#ordered-migrations) · [Test repositories](#run-the-generated-tests)

<a id="codegen-pipeline"></a>
<a id="smithplates-sql-outputs"></a>

## Configuration

Save this as `settings.json` beside your Smithy build configuration. Import
the matching [trait models](../../rust/traits/models/) during assembly.

```json
{
  "python": {
    "sql": {
      "sqlite": {"enable": true, "migrationLocation": "db/migrations/sqlite"},
      "postgres": {"enable": true, "migrationLocation": "db/migrations/postgres"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

[Run the CLI](rust-run.md) with your projected Smithy 2.0 JSON model in
`model.json` and a fresh output directory:

```sh
smithplates --settings settings.json --output out < model.json
```

| If you need… | Configure… | Check under `out/` |
| --- | --- | --- |
| Schema only | Model tables; no service required. Enable each dialect you need. | `<migrationLocation>/v1_initial_schema.sql` for each enabled dialect |
| Python types and interfaces only | Keep `outputs` and the services. Omit both dialect blocks. | `src/generated/<namespace>/models/`, enum modules and `*_protocol.py` |
| Async repositories | Choose `sqlite` (`aiosqlite`), `postgres` (Psycopg 3), or both. | `sqlite/*_aiosqlite.py` or `postgres/*_psycopg.py`, transaction helpers, migration services and eligible tests |
| Changes since a release | Add [`migrationDiff`](#forward-migrations) to `python.sql`. | One upgrade script per enabled dialect with pending changes, unless marked `performed` |
| A runner for multiple files | Add [`migrationEngine.enabled`](#ordered-migrations) to `python.sql`. | Replacement runners and `_migration_engine.py`, not additional SQL |

Both dialects default to disabled. Each enabled dialect needs a relative
`migrationLocation` **directory**, not a `.sql` filename. Use separate
directories for different dialects. If you also enable the same dialect in
`java.sql`, use the same path. Keep a nonempty `outputs` array with both
directories per entry, even for DDL alone.

<a id="sql-database-service-codegen"></a>

### Package selected services

To split the [Petstore repositories](../../example/petstore-smithy-spec/petstore/db/database.smithy),
merge this settings fragment into `python.sql`, replacing its `outputs` array:

```json
{
  "outputs": [
    {"services": ["petstore.db#PetRepository"], "sourceOutputDir": "pets/src/generated", "testOutputDir": "pets/tests"},
    {"services": ["petstore.db#OrderRepository"], "sourceOutputDir": "orders/src/generated", "testOutputDir": "orders/tests"}
  ]
}
```

Omit `services` to select all. Filters choose repository code, **not**
tables. Smithplates validates the projection and generates one full schema
per dialect before selection. For separate databases, project the tables
separately. For this split, copy `out/db/migrations/` into each package's
`db/migrations/` directory so its generated tests find the snapshots.

With the first configuration, import `generated.petstore.db` from `out/src`.
For example, compare the [order protocol](../../example/python/src/generated/petstore/db/order_repository_protocol.py)
with its [SQLite](../../example/python/src/generated/petstore/db/sqlite/order_repository_aiosqlite.py)
and [PostgreSQL](../../example/python/src/generated/petstore/db/postgres/order_repository_psycopg.py)
implementations. See [SQL settings](configuration.md#sql-settings) for
package overrides and the [Python SQL deck](../../templates/python/src/db/outputs.json)
for exact paths. String and integer enum files are generated separately.

<a id="trait-cheat-sheet"></a>
<a id="modeling-conventions"></a>

## Model tables and keys

Keep [database shapes separate from HTTP shapes](integration.md#http-and-sql-model-separation).
Give each `@sqlTable` a physical name and at least one `@sqlPrimaryKey`
member. Mark several members for a composite key. Primary keys, generated
columns and `@required` members are non-null; other columns allow SQL `NULL`.

<a id="quick-example"></a>

Smithy fragment from [Petstore](../../example/petstore-smithy-spec/petstore/db/database.smithy);
the namespace, imports and referenced `Store` table are in that file:

```smithy
@sqlTable(name: "categories")
structure Category {
    @sqlPrimaryKey
    @sqlAutoUuid
    id: String
    @required
    @sqlVarchar(maxLength: 128)
    name: String
    @sqlForeignKey(references: "petstore.db#Store")
    @required
    store_id: String
}
```

Supply `name` and an existing store's UUID on insert. Read the generated
category UUID from `CreateCategoryRecordOutput.id`. Despite the `String`
target, `store_id` inherits UUID storage from `Store.id`.

| Task | Member annotation and constraint |
| --- | --- |
| Rename a column | `@sqlColumn(name: "account_id")` changes SQL, not the Smithy member used in operations. |
| Set column order | `@sqlColumnIndex(index: 10)` sets a unique integer weight. Unweighted members come first in declaration order, then weighted members in ascending order. Created and updated timestamps default to weights 2147483646 and 2147483647. |
| Generate a key | Use `@sqlAutoUuid` on a string or `@sqlAutoIncrement` on a single `Integer` primary key. SQLite uses `INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT`; PostgreSQL uses `GENERATED ALWAYS AS IDENTITY`. |
| Track writes | Use `@sqlCreatedTimestamp` or `@sqlUpdatedTimestamp` on `Timestamp`. Both default on insert. Generated updates refresh only the latter; hand-written updates must do this themselves. |
| Index a column | Choose `@sqlIndex` or `@sqlUniqueIndex`, never both. Set `name` to override `idx_<table>_<column>` or `uidx_<table>_<column>`. |
| Reference a row | Set `@sqlForeignKey(references: "namespace#Table")` for a single primary key. To target a specific unique column, supply `column` with its exact physical spelling. Add `@sqlUniqueIndex` on the referring member for one-to-one storage. |

Use unquoted, nonreserved SQL names starting with an ASCII letter or `_`,
followed by ASCII letters, digits or `_`. Keep PostgreSQL identifiers and
enum labels within 63 bytes. Allow space for generated index, constraint
and identity sequence names. Match non-UUID storage types at **each**
foreign key link. A case-only column match can retain the source type
instead of inheriting the target type.

### Choose a column type

| Smithy target or trait | SQLite | PostgreSQL |
| --- | --- | --- |
| `String` | `TEXT` | `TEXT` |
| `@sqlVarchar(maxLength: n)` on string or member | `TEXT` with a length check | `VARCHAR(n)` |
| `@sqlUuid` or `@sqlAutoUuid` | Canonical UUID text | `UUID` |
| `Integer`, `Long` | `INTEGER`, `BIGINT` | `INTEGER`, `BIGINT` |
| `Boolean`, `Blob` | `TEXT`, `BLOB` | `BOOLEAN`, `BYTEA` |
| `enum`, `intEnum` | `TEXT` or `INTEGER` with a value check | Native string enum or `INTEGER` with a value check |
| `Timestamp` (default or `date-time`) | `TEXT` | `TIMESTAMPTZ` |
| `@timestampFormat("epoch-seconds")` | `REAL` | `DECIMAL(13, 3)` |
| `Document` or `@sqlJson` | JSON text | `JSONB` |

Use named scalar shapes with the same underlying types. Don't use
`http-date`, direct decimal or floating-point columns, or combine
`@sqlUuid` with `@sqlVarchar` or `@sqlJson`. For typed collections and
nested objects, use [JSON columns](#python-json-value-mapping).

Smithy timestamps denote instants. PostgreSQL returns aware datetimes;
the session time zone changes their displayed offset. Before converting
an old `TIMESTAMP`, establish the zone used to write it. Use the SQL
fragment `USING occurred_at AT TIME ZONE 'UTC'` **only** for historical UTC
values. Never let the migration session choose the zone implicitly.

## Choose a repository query

Give each `@sqlService` a nonempty `version` and at least one operation
directly in `operations`. Don't use Smithy resources. For the four generated
Python queries, put one derive trait on the **operation**. Set `targetTable`
to the table's absolute shape ID and use `input: DerivedStruct`. You pass
the derived fields as method arguments, including `None` for nulls.

| Task | Operation trait | What you supply and get back |
| --- | --- | --- |
| Insert | `@sqlDeriveInsert` | Supply every non-generated column. Name output fields after the table members you want in `RETURNING`. Include the key to read the new row. Neither `Unit` nor `DerivedStruct` is a valid output. |
| Look up one row | `@sqlDeriveSelectOne` | Supply every primary key member. Set `output` to the table shape, or to `DerivedStruct` **with joins**. A missing row returns `None`. |
| Replace writable values | `@sqlDeriveUpdate` | Supply every key, including generated keys, and all non-key fields except managed timestamps. You need at least one writable field. Return a structure with one `Boolean` member, false if no row matched. |
| Delete | `@sqlDeriveDelete` | Supply every key. Return a structure with one `Boolean` member, false if nothing was deleted. |

Use structure outputs with Java Smithy. The Rust generator also understands
projected scalar insert results matching a key target, and bare `Boolean`
update/delete results. A scalar insert selects the first matching key in
Smithy declaration order, independent of `@sqlColumnIndex`. A one-member
structure still returns a model.

If all foreign keys in a cycle are non-null, Smithplates rejects derived
inserts into that cycle. Creating the tables doesn't make the first insert
possible. If the relationship is genuinely optional, insert with `None`
and link the rows later. Otherwise plan the writes yourself.

### Fetch related rows

Smithy operation fragment from [Petstore](../../example/petstore-smithy-spec/petstore/db/database.smithy):

```smithy
@sqlDeriveSelectOne(
    targetTable: "petstore.db#Order",
    joins: [{table: "petstore.db#OrderLine", tableAlias: "ol"}]
)
operation GetOrderRecord {
    input: DerivedStruct
    output: DerivedStruct
}
```

`OrderLine.order_id` points back to `Order`. The repository uses a left join
for this reverse relationship, so an order without lines returns
`order_lines=[]`, not `None`. A reverse join yields a list even when a
unique index limits it to one row, as with `GetPetRecordResult.pet_profiles`.

- In the forward direction you get a single object. Use `type: "left"` to
  keep the parent when an optional reference is absent. The default
  `inner` can filter it out. Missing parents also make later left-joined
  objects optional, even across required references.
- Order joins so each table has one unambiguous relationship to the nearest
  preceding related table. Smithplates derives the `ON` condition. Use
  distinct `tableAlias` values. You can't repeat the primary table.

### Write a custom query

For a partial update, list, aggregate or paginated search, implement the
query in application code. Declaring an operation alone gives you a
protocol method, not executable SQL.

- `@sqlUpdate(tableRef: "...")` validates an input **structure**. Include
  every key and at least one other table member; omit managed timestamps.
  This doesn't generate a Python update method body.
- `@sqlDeriveSelect` uses a bind-parameter structure, `from` and
  `output: DerivedStruct`. The query validator understands projections,
  joins, equality predicates, grouping, ordering and limits. **The bundled
  Python drivers reject this trait.** Don't use it as a list-returning
  version of `@sqlDeriveSelectOne`.

## Python UUID values

Use `uuid.UUID` for `@sqlUuid` string shapes or members, `@sqlAutoUuid`
and references to UUID columns. A shape name alone never implies UUID.
Named UUIDs remain aliases such as `AccountId = uuid.UUID`. Other text IDs
stay `str`. Use string targets for UUID references in Python; a Java-only
association can target the entity.

- Generate caller-owned keys with `uuid.uuid4()`. Parse incoming text with
  `uuid.UUID(text)` and handle `ValueError`. Pass UUID objects, not strings
  (`TypeError`), or `None` for nullable fields. Omit generated keys on
  insert. Convert back with `str(value)` at the HTTP boundary.
- Joined rows, insert results and reused input structures inherit UUID
  types. `@sqlUpdate` matches table members by name; `@sqlDeriveSelect`
  equality predicates bind inputs to columns even when names differ. Use
  separate shapes if a field would need both text and UUID codecs.
- For `RETURNING`, keep nullable UUID or UUID-containing JSON columns
  optional. Match collection key and value types, nesting and `@sparse`
  exactly. Declare matching UUIDs if the result is also a table or JSON
  payload. Conflicting declarations and inferred types fail generation.

**Before upgrading SQLite**, check every existing UUID column for invalid
text and keys that collide after `str(uuid.UUID(text))`. SQLite compares
text literally: even valid uppercase or unhyphenated IDs can miss lookups.
Resolve collisions, then normalize keys **and all references together** in
one migration. Use SQL `NULL` for missing IDs, not `""`. See how [Petstore
handles old empty `owner_id` values](../../example/python/src/server/database.py).
PostgreSQL uses Psycopg's native UUID adapter.

Use valid Python identifiers for aliases, including inherited ones. Avoid
keywords, method names, module attributes such as `__name__`, generated
helpers, `Protocol`, `TypeVar` and built-ins such as `str`, `list` and
`isinstance`. PostgreSQL epoch bindings also use `round`. Import aliases
from the models module: aliases used only inside JSON need not appear in
the repository module.

## Python JSON value mapping

Use `Document` for untyped JSON. Put `@sqlJson` on a table member targeting
a structure, union, list or string-keyed map for typed values. You can nest
collections, but don't define recursive collection types. SQLite stores text;
Psycopg binds JSONB with `Jsonb`.

| Python value | Stored JSON |
| --- | --- |
| `datetime`, `Decimal`, `bytes` | ISO-8601, exact decimal and hexadecimal strings, respectively |
| UUID value or map key | Canonical UUID string. Readers reject distinct keys that decode to the same UUID with `ValueError`. |
| Empty list or map | `[]` or `{}`. An absent nullable collection stays SQL `NULL`, not a JSON `null` document. |
| `None` element or map value | JSON `null` in a `@sparse` collection. Handle existing nulls in a [manual revision](#manual-revisions) before removing `@sparse`. |

Named scalars use their primitive codecs. Enums and named UUIDs retain
their names. In operation inputs and outputs, JSON readers convert scalar
`epoch-seconds` numbers or ISO timestamps to `float`; derived selects return
those columns as `datetime`. A table also used as a union payload can expose
`float | datetime`. JSON writes accept both and store UTC ISO timestamps,
treating naive datetimes as UTC.

### Decoded union columns

If you read JSON yourself, pass a decoded mapping to `validate_<union>` in
the service models module. Example using [Petstore's order models](../../example/python/src/generated/petstore/db/models/order_repository_models.py)
with `example/python/src` on `PYTHONPATH`:

```python
from generated.petstore.db.models import order_repository_models as models

state = models.validate_fulfillment_state({"pending": "packed"})
assert isinstance(state, models.FulfillmentStatePending)
assert state.pending == "packed"
```

The helper needs neither Pydantic nor a database driver. It constructs
nested dataclasses and requires exactly one **known** variant, otherwise
it raises `ValueError`. Extra unknown keys are ignored. Supply all structure
fields, using `None` for nulls. It doesn't enforce scalar constraints.
For `cancel: Unit`, `{"cancel": {}}` becomes `cancel=None`. Repository
writes restore `{}`; Pydantic's default JSON dump emits `null`.

Keep payload, variant and validator names distinct. Each service package
includes the enums its validators need, even from other namespaces.
Enum modules named `models` or matching an enabled dialect get `_enum`;
Python keywords in module paths get a trailing underscore.

## Initialize a database

Use the default runner for a **fresh database with one snapshot**. Review
`v1_initial_schema.sql` first. SQLite declares foreign keys inside tables.
PostgreSQL creates enum types, tables and indexes before adding foreign
keys with `ALTER TABLE`. Enable foreign key enforcement on your SQLite
application connections.

Pass the directory containing the snapshot to `SqliteMigrationService` or
`PsycopgMigrationService`. Call `await service.migrate_all()` before repository
calls and commit the connection. See [SQLite wiring](getting-started.md#minimal-sql-wiring-python).
The default runner records `v1`, a schema hash and application time in
`_smithplates_migrations`. It checks for drift on later runs. Rebuilding
the snapshot or adding `v2` does **not** upgrade that database.
`migrate_all()` ignores unregistered files; `list_migration_files()`
rejects unexpected `.sql` files.

If you want the generated runner to apply future files, choose
[ordered migrations](#ordered-migrations) **before** initializing. Generating
a diff and running it are independent decisions.

## Forward migrations

Use `python.sql.migrationDiff` to compare **two projected Smithy models**.
The generator doesn't inspect your database, read revision history or
execute SQL. Follow the [three-release example](../../templates/python/tests/sql-migration-engine/test_migrations.py)
to separate snapshots from upgrades.

1. Save the previous release's projected Smithy 2.0 JSON AST, for example
   `build/smithy/source/model/model.json`, as `schema/previous.json` under
   the project root. Keep it outside current sources. Use the same projection
   and imports for `current.json`.
2. Match [`baselineStorage`](#identify-the-baseline-storage) to the **deployed schema**, not the generator
   you're running. The AST contains no generator version. This complete
   `settings.json` assumes transitive UUID storage:

```json
{
  "python": {
    "sql": {
      "sqlite": {"enable": true, "migrationLocation": "bootstrap/sqlite"},
      "postgres": {"enable": true, "migrationLocation": "bootstrap/postgres"},
      "migrationDiff": {
        "baseline": "schema/previous.json",
        "baselineStorage": "current",
        "version": 2,
        "outputDirectory": "upgrades"
      },
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

3. Run `smithplates --settings settings.json --output out < current.json`
   with a fresh `out/` directory. Keep `outputDirectory` relative to that root and
   separate from every snapshot directory. Adding optional `label: String`
   to `records#Item` produces the SQL fragment
   `ALTER TABLE items ADD COLUMN label TEXT;` in
   `out/upgrades/sqlite/v0000000002_model_diff.sql` and
   `out/upgrades/postgres/v0000000002_model_diff.sql`. An unchanged schema
   produces no delta. Don't mistake an old file for a new result.
4. Review each script for locking, data conversion and deployment order.
   Back up the database and rehearse on a copy. Compare upgraded rows and
   constraints with a fresh install. **Never apply a rebuilt snapshot and
   its delta together**: the snapshot already includes the changes.
5. Keep each dialect's previous revisions intact. After release, save the
   new projection as the next baseline and increase `version` (integer
   2–2147483647). Use `current` once the deployed schema uses current storage.

### Identify the baseline storage

| `baselineStorage` | How the generator interprets the old projection |
| --- | --- |
| `legacy` (default) | Foreign keys inherit the immediate target's declared storage. `@sqlVarchar` precedes `@sqlUuid`; a UUID-marked reference to a text key uses text. |
| `current` | UUID storage follows the full foreign key chain. Other types still depend on the immediate target. |

Both modes validate the **new** model strictly. For example, `Leaf.id`
references `Middle.id`, which references UUID `Root.id`. If `Middle.id`
declared `@sqlVarchar(maxLength: 32)`, legacy SQLite limited `Leaf.id` to
32 characters. Rebuild that column for 36-character UUIDs. Legacy PostgreSQL
would declare `VARCHAR(32)` referencing `UUID`, an invalid pairing. Inspect
what actually deployed before converting data. Remove conflicting traits and
supply a manual revision where storage changes. If `Leaf.id` already uses
UUID storage, dropping the obsolete length alone needs no delta.

### Decide whether to supply SQL

Smithplates matches absolute table IDs and member names. It can create
tables with indexes and foreign keys, append nullable columns without
foreign keys, and add ordinary indexes. A new unique index is automatic
only on a new table or new nullable column. PostgreSQL creates each new
string enum type once; SQLite uses checks. Use named column lists: appended
columns may have different positions from a fresh install.

Removals, renames, reordering existing columns, adding required columns or
foreign keys to existing tables, changing types, stored JSON shapes, enum
values, nullability, generation, keys or existing indexes, and making
existing data unique need review. An unsafe diff without a matching action
fails before publication. Read the dialect, table and reason in the diagnostic.

### Manual revisions

For the next release, set `version` to `3` and use the revision 2 projection
as your baseline. To rename `label` to `title`, add this Smithy fragment
to `records` with `smithplates.codegen.sql#sqlManualMigration` imported:

```smithy
@sqlManualMigration(
    version: 3
    tables: ["records#Item"]
    sqlite: {up: "ALTER TABLE items RENAME COLUMN label TO title;"}
    postgres: {up: "ALTER TABLE items RENAME COLUMN label TO title;"}
)
structure RenameItemLabel {}
```

- Use one annotated structure for the version in the new projection. A
  dedicated structure survives table deletion. List **all** changed table
  IDs, including additions and removals. Keep historical annotations at
  their original versions; don't reuse a version already in the baseline.
- Supply one action per affected dialect. `up` replaces the **entire**
  script for that dialect, including otherwise automatic changes. Include
  dependent objects and backfills in execution order. Smithplates copies
  SQL verbatim and can't verify its effects. Split independent rollouts.
- Only for work already completed everywhere, you can replace an action
  with the fragment `postgres: {performed: "Renamed items.label to title."}`.
  `performed` emits no file, doesn't update history and can't clear drift
  or replay a change on a fresh install. Reconcile history first. An
  omitted dialect still needs a safe automatic plan.

## Ordered migrations

Add the settings fragment `"migrationEngine": {"enabled": true}` under
`python.sql` alongside at least one enabled dialect. Use the bundled SQL
deck and select an `@sqlService`. Keep the generated
`_migration_engine.py` beside the dialect packages in each selected service
namespace. This replaces the runners at the same import paths without
changing the DDL. You can use it with or without `migrationDiff`.

1. Start with an empty SQLite database or empty PostgreSQL schema. **The
   default runner's three-column history is incompatible.** For an existing
   installation, keep its runner or test a data transfer to a newly
   initialized database. Don't delete history to bypass a mismatch.
2. For each dialect, copy the **original** `v1_initial_schema.sql` into a
   dedicated version-controlled directory, such as `migrations/sqlite/`.
   Append reviewed upgrades, for example `v0000000002_model_diff.sql` from
   `out/upgrades/sqlite/`. Never replace that first file with a rebuilt
   snapshot. Deploy the complete flat directory.
3. At startup, run `migrate_all()` on a dedicated idle connection with
   default tuple rows. Use only trusted, transactional UTF-8 SQL. Omit
   transaction control, session changes and client commands.

Python wiring for the `records` example, with both drivers installed and
the generated package on `PYTHONPATH`. Call the function for your dialect
from the directory containing `migrations/`:

```python
from pathlib import Path

import aiosqlite
import psycopg
from generated.records.sqlite.sqlite_migrations import SqliteMigrationService
from generated.records.postgres.psycopg_migrations import PsycopgMigrationService


async def migrate_sqlite(database: Path) -> None:
    async with aiosqlite.connect(database) as db:
        await SqliteMigrationService(db, Path("migrations/sqlite")).migrate_all()


async def migrate_postgres(dsn: str) -> None:
    async with await psycopg.AsyncConnection.connect(dsn) as db:
        await PsycopgMigrationService(db, Path("migrations/postgres")).migrate_all()
```

Use `aiosqlite>=0.22` and SQLite 3.33+ for the runner. Check feature
requirements separately: derived `RETURNING` needs SQLite 3.35+ and managed
epoch timestamps use `unixepoch('subsec')` (3.42+). The runner uses `main`,
temporarily enables foreign keys and installs an authorizer. Don't supply a
connection with another authorizer. For PostgreSQL use Psycopg 3 and PL/pgSQL.
Keep all DDL in `current_schema()`. Each transaction uses UTC, ISO/MDY dates,
`postgres` intervals, hex byte strings, `extra_float_digits = 3`, standard
conforming strings and default identifier quoting to stabilize catalog text.

### Check history and recover from failure

`list_migration_files()` selects top-level `.sql` files, extension case
insensitive. `v1_initial_schema.sql` comes first if present. Remaining names
sort case-sensitively with numeric digit runs (`v2` before `v10`), then by
exact name. Migration fails for a missing directory or no SQL files.
`migrate_next()` applies one file and returns `True`, or `False` when current.

Each step locks out other runners, verifies the applied file prefix and
checks the live schema against the last recorded hash, even when current.
The script and its `_smithplates_migrations` row commit together. Check
`position`, filename (`version`), SHA-256 of original bytes (`file_hash`),
resulting `schema_hash` and `applied_at`. With the first two files, a new
database gets two rows; a database at revision 1 gains only the second.

- A failed step leaves earlier steps committed. Fix only the pending script
  and retry. Missing, edited or reordered applied files and schema drift
  raise `ValueError`. Restore the original bytes or investigate and reverse
  out-of-band DDL before retrying.
- The hash covers sorted catalog records, excluding history. SQLite checks
  stored SQL for tables, indexes, views and triggers. PostgreSQL checks
  relations, partitions, columns, defaults, constraints, indexes, views,
  triggers, sequence definitions and ownership, and enum labels.
- Check row data, current sequence values, grants and function bodies
  separately. Restrict writes to history and prevent concurrent manual
  DDL. Test database upgrades on a copy: catalog text can change.

<a id="optional-transaction-parameter"></a>

## Group calls in one transaction

Every repository method takes a keyword-only `transaction: T | None = None`.
With `None`, the helper wraps **one call**, not a series of calls. To make a
series atomic, use one connection, pass its handle to every call and let
exceptions reach the transaction owner.

| Backend | With `transaction=None` | With a handle |
| --- | --- | --- |
| SQLite | `BEGIN`, execute, commit; roll back on an exception | Pass the `aiosqlite.Connection` after `BEGIN`. SQL runs on that connection. You commit or roll back. |
| PostgreSQL | Enter `self._connection.transaction()`; this can be a savepoint inside another transaction. | Pass `psycopg.AsyncTransaction` from the repository's connection. It suppresses the wrapper; SQL still runs on `self._connection`. A handle from another connection doesn't redirect it. |

Python fragments for the [quickstart Widget model](getting-started.md#author-a-sql-model).
Run each inside an async function with `repo` constructed on the migrated
`connection` for that dialect and an unused ID.

SQLite:

```python
await connection.execute("BEGIN")
try:
    created = await repo.create_widget(id="w2", name="sample", transaction=connection)
    if await repo.get_widget(id=created.id, transaction=connection) is None:
        raise RuntimeError("Missing widget")
    await connection.commit()
except BaseException:
    await connection.rollback()
    raise
```

PostgreSQL (enable `postgres` for this variant):

```python
async with connection.transaction() as tx:
    created = await repo.create_widget(id="w2", name="sample", transaction=tx)
    if await repo.get_widget(id=created.id, transaction=tx) is None:
        raise RuntimeError("Missing widget")
```

<a id="python-row-mapping-postgres-vs-sqlite"></a>

After commit, read `w2` outside the transaction. Use separate connections
for independent concurrent transactions. SQLite maps tuple rows after
fetching without changing `connection.row_factory`; Psycopg can set
`class_row` or `dict_row` per cursor. Neither isolates transactions on a
shared connection. See [Python OpenTelemetry](python-opentelemetry.md) for
grouped transaction tracing and metrics.

<a id="full-reference"></a>

## Run the generated tests

Use Python 3.12+ and the [test dependencies](../../language-test-harnesses/python/pyproject.toml),
including pytest, pytest-asyncio and both drivers. Keep the generated
`tests/conftest.py`: it imports Psycopg even for SQLite. Keep your own
fixtures separate. For strict mypy, add the generated `postgres/stubs`
directory to `mypy_path` for the Testcontainers stub.

With the first settings and Petstore, run from your project root:

```sh
PYTHONPATH=out/src python -m pytest out/tests/petstore/db/sqlite
```

For PostgreSQL, use **only a dedicated test server**. If you set
`SMITHPLATES_TEST_POSTGRES_DSN`, the role must be able to create and drop
databases. Each module creates and drops a unique disposable database;
it never migrates the database named in the DSN. Without the variable,
install Testcontainers and run Docker for a disposable PostgreSQL server.

```sh
PYTHONPATH=out/src python -m pytest out/tests/petstore/db/postgres
```

Look for lifecycle, transaction commit and rollback cases in
`test_*_derived_sql.py`. Each service needs a selected insert returning
the single primary key and a select-one for the same table. The suite
chooses one eligible table per service and exercises update/delete when
available. Add your own coverage for other tables, composite keys,
alternate insert projections and custom SQL. Check the [schema traits](../../rust/traits/models/smithplates.codegen.sql.smithy)
and [operation traits](../../rust/traits/models/smithplates.codegen.sql.service.smithy)
if the methods or tests you expected are missing.
