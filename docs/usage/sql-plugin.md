# SQL plugin

Generate an initial SQLite or PostgreSQL schema and Python repositories with
the [unreleased Rust CLI](rust-run.md). Check [drivers and test prerequisites](support.md#sql-and-migrations)
or run the [SQLite quickstart](getting-started.md#sql-quickstart).

For optional repository and transaction tracing, timings and row counts, see
[Python OpenTelemetry](python-opentelemetry.md).

Python SQL `@sqlJson` columns support lists and string-keyed maps, including
structure elements and nullable collections. SQLite stores JSON text; PostgreSQL
binds collections through Psycopg's native `Jsonb` adapter. An absent nullable
collection remains SQL NULL rather than a JSON `null` document. Generated
integration tests exercise collection insert/read/update round trips.

PostgreSQL date-time Timestamp members are stored as `TIMESTAMPTZ`: Smithy
timestamps represent instants, not local wall-clock times. PostgreSQL returns
timezone-aware datetimes and changes only their displayed offset when a session
time zone changes. Epoch-seconds storage remains numeric. When upgrading a
legacy `TIMESTAMP` column, use an explicit conversion with the actual historical
storage zone (for example `USING occurred_at AT TIME ZONE 'UTC'` only when old
values were stored in UTC); do not rely on the migration session's default zone.

Generated Python PostgreSQL integration tests can use an existing test server
through `SMITHPLATES_TEST_POSTGRES_DSN`. The role must be allowed to create and
drop databases: each test module owns a uniquely named disposable database and
never migrates the database in the supplied DSN. When the variable is omitted,
the fixture starts a disposable PostgreSQL Testcontainers server instead. This
lets CI service containers run tests without requiring access to Docker's
published host ports. Use a dedicated test server, not a production DSN.

## Codegen pipeline

Smithplates reads tables, relationships and derived operations from the
projected model. It creates schema DDL for enabled dialects, then expands
the output deck for selected services. Service filters limit repository
generation; they do not limit the tables in the migration.

| Path | `settings.json` config | Generated artifacts |
|------|---------------------------|---------------------|
| **Schema and migrations** | `python.sql.<dialect>` with `enable: true` | `v1_initial_schema.sql` under `migrationLocation` and a migration service for the dialect |
| **Forward migrations** | `python.sql.migrationDiff` | [One incremental SQL file per enabled dialect](#forward-migrations) when the schema changes |
| **SQL database service codegen** | `python.sql` | Query models, repository interfaces, dialect-specific implementations and derived-query integration tests |
| **[Java entities](java-jpa.md)** | `java.sql` | Jakarta Persistence mappings for all modeled tables |

See [generator architecture](../contributing/rust-generator.md) and [configuration](configuration.md).

## Trait cheat sheet

| Trait / shape | Apply to | Purpose |
|---------------|----------|---------|
| `@sqlTable` | structure | Marks a persistence table |
| `@sqlManualMigration` | structure | Supplies a revision's SQL or records completed work per dialect |
| `@sqlPrimaryKey` | member | Primary key column |
| `@sqlAutoUuid` | string member | DB-generated UUID PK (omit from inserts) |
| `@sqlAutoIncrement` | `Integer` member | Serial PK (SQLite `AUTOINCREMENT` / Postgres `IDENTITY`; omit from inserts) |
| `@sqlForeignKey` | member | FK to another `@sqlTable` |
| `@sqlIndex` / `@sqlUniqueIndex` | member | Secondary / unique indexes (unique FK → one-to-one) |
| `@sqlColumn` / `@sqlVarchar` / `@sqlUuid` / `@sqlJson` | member (or type) | Column naming and SQL types |
| `@sqlCreatedTimestamp` / `@sqlUpdatedTimestamp` | member | Managed timestamps (omit from insert/update inputs) |
| `DerivedStruct` | operation I/O | Sentinel expanded by derive traits |
| `@sqlDeriveInsert` / `Update` / `Delete` / `SelectOne` / `Select` | operation | Generate DML from the target table |
| `@sqlService` | service | Repository service with a flat `operations` list |

Import the archive's `models/` directory when assembling your model.
See the [schema traits](../../rust/traits/models/smithplates.codegen.sql.smithy)
and [query and service traits](../../rust/traits/models/smithplates.codegen.sql.service.smithy)
for selectors and arguments.

## `smithplates` SQL outputs

| Config | Output |
|--------|--------|
| Enabled dialects (`sqlite`, `postgres`) | Versioned migration `.sql` files under `migrationLocation` (SQL IR → dialect DDL); initial `v1_initial_schema.sql` contains full schema DDL (`CREATE TABLE`, indexes, enums, foreign-key constraints) |
| Python `sql` target | Query models and `Protocol` interfaces per `@sqlService`; enabled dialects add implementations and tests for eligible derived queries |
| Java `sql` target | One Java entity per `@sqlTable`, even without an `@sqlService` or enabled dialect |

## Modeling conventions

- Annotate **structures** with `@sqlTable`; put `@sqlPrimaryKey`, `@sqlForeignKey`, `@sqlIndex`, and column traits on **members**.
- Use `@sqlAutoIncrement` on an `Integer` primary-key member for database-generated serial columns (`INTEGER PRIMARY KEY AUTOINCREMENT` on SQLite, `GENERATED ALWAYS AS IDENTITY` on Postgres). Auto-increment columns are omitted from derived insert inputs; they must still appear on `@sqlUpdate` structures when they identify the row.
- Use `@sqlAutoUuid` for database-generated UUID primary keys (implies `@sqlUuid`; same insert/update rules as auto-increment).
- Use a **dedicated SQL namespace** (for example `example.db`) separate from HTTP API namespaces. Do not share shapes with `@httpService` models; see [Integration — HTTP and SQL model separation](integration.md#http-and-sql-model-separation).
- Use flat `operations` lists on `@sqlService` services, not Smithy `resources` (resource properties cannot carry SQL member traits).
- Derive DML with `@sqlDeriveInsert`, `@sqlDeriveUpdate`, `@sqlDeriveDelete`, `@sqlDeriveSelectOne`, or `@sqlDeriveSelect` on operations; use `DerivedStruct` as derive input (and derive-select output). `@sqlDeriveInsert` rejects target tables that participate in a cycle made entirely of `@required` foreign-key members, because safely inserting those rows requires deferred constraint evaluation. Cycles with at least one optional FK remain derivable.
- `@sqlDeriveSelectOne` accepts optional `joins`; when present, output must be `DerivedStruct` and codegen expands nested joined table structures from `@sqlForeignKey` cardinality (singular member for many-to-one/one-to-one, list member for one-to-many). Each join resolves its `ON` clause from the nearest preceding related table. Singular members are optional for optional foreign keys. In a chain of left joins, a missing parent also makes subsequent joins through that parent optional, even for `@required` foreign keys.
- Bind repository SQL to service methods by matching operation shape ids on derive traits.

### Quick example

```smithy
$version: "2.0"
namespace example

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlDeriveInsert
use smithplates.codegen.sql#sqlForeignKey
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlTable(name: "bars")
structure Bar {
    @required
    @sqlPrimaryKey
    id: String
}

@sqlTable(name: "foos")
structure Foo {
    @required
    @sqlPrimaryKey
    id: String
    @sqlForeignKey(references: "example#Bar")
    bar_id: String
    name: String
}

@sqlDeriveInsert(targetTable: "example#Foo")
operation CreateFoo {
    input: DerivedStruct
    output: CreateFooOutput
}

structure CreateFooOutput {
    @required
    id: String
}

@sqlService
service FooRepository {
    version: "1"
    operations: [CreateFoo]
}
```

## Forward migrations

Save the **previous release's projected Smithy 2.0 JSON model** as
`schema/previous.json` under the project root. For example, take
`build/smithy/source/model/model.json` from the previous Smithy build.
Use the same projection and imports for both revisions. Include the old
model only as a baseline file, outside the current Smithy sources.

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
      "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}]
    }
  }
}
```

Run `smithplates --settings settings.json --output out < current.json`
with the new projection. Start with a clean output root. Adding an optional
`label: String` to `@sqlTable(name: "items")` produces
`ALTER TABLE items ADD COLUMN label TEXT;` in each of:

- `out/upgrades/sqlite/v0000000002_model_diff.sql`
- `out/upgrades/postgres/v0000000002_model_diff.sql`

Review and commit each dialect's flat directory of revisions. Preserve prior
files. Use increasing integer versions (2 through 2147483647); the generator
reads no migration history. After release, replace the baseline with the
new projection and increment `version`. Unchanged SQL schemas emit no delta.
Use the full `bootstrap/<dialect>/v1_initial_schema.sql` snapshot only for
fresh databases. Applying this updated snapshot and its delta together
would duplicate changes. See [runner limits](limitations.md#migrations).

The generator matches tables and members by Smithy ID across the two models.
It creates new tables with indexes and foreign keys, appends nullable columns
without foreign keys and creates ordinary indexes. Use named column lists:
appended columns may occupy different positions in a fresh snapshot.
Reordering existing columns requires a manual revision. A new unique index is
automatic only on a new table or new nullable column. PostgreSQL creates
new string enum types once; SQLite uses inline checks. Use unquoted SQL
identifiers containing ASCII letters, digits and underscores, starting with
a letter or underscore. Avoid reserved words. With PostgreSQL enabled,
keep enum labels and names within 63 bytes, including generated names for primary indexes,
foreign keys and identity sequences. Chained foreign keys inherit UUID
storage. For other types, match SQL types at each link. Spell an explicit
foreign key `column` exactly as declared to inherit its SQL type.

A case-only match keeps the source
member's type for snapshot compatibility. Review locking and deployment
order before applying SQL.

Set `migrationDiff.baselineStorage` to match the **deployed snapshot**.
The projected JSON does not record which generator produced its DDL.

- `legacy` (default): foreign keys used the immediate target's declared
  traits. `@sqlVarchar` took precedence over `@sqlUuid`, and a UUID-marked
  foreign key to a text key used text storage.
- `current`: UUID storage follows the foreign key chain. Use this for
  snapshots generated with transitive UUID inheritance. Switch to `current`
  when you replace a legacy baseline after upgrading.

For example, suppose `Leaf.id` references `Middle.id`, which references
`Root.id` marked `@sqlUuid`. If `Middle.id` declared `@sqlVarchar(maxLength: 32)`,
legacy SQLite checked `length(id) <= 32` on `Leaf`. Rebuild it to accept
36-character UUIDs. Legacy PostgreSQL emitted `VARCHAR(32)` on `Leaf`, which
cannot reference `Middle`'s `UUID` column. Check the deployed schema before
converting values. Remove conflicting traits from the new model and supply
`@sqlManualMigration` for each enabled dialect. A `current` baseline already
uses UUID storage on `Leaf`; removing that length trait alone needs no delta.

### Manual revisions

Removals, renames, required column additions, changes to types, stored JSON
shapes, enum values, nullability, generation, keys or indexes, and unique indexes over existing
data require review. Generation fails before publishing files. Diagnostics
identify the dialect, table or member, reason and required annotation.
For example, to rename `label` to `title`:

```smithy
$version: "2.0"
namespace inventory

use smithplates.codegen.sql#sqlManualMigration

@sqlManualMigration(
    version: 2
    tables: ["inventory#Item"]
    sqlite: {up: "ALTER TABLE items RENAME COLUMN label TO title;"}
    postgres: {performed: "Renamed items.label to title in all PostgreSQL databases."}
)
structure RenameItemLabel {}
```

- Put one annotation for this version on a structure in the current
  projection. A dedicated structure also works when a table has been
  deleted. List **all** changed table IDs, including additions and removals.
- Supply one action per affected dialect. `up` replaces the **entire**
  forward script for that dialect, including otherwise automatic changes.
  Include backfills and dependent objects in execution order. SQL is copied
  verbatim. Review it as executable code; Smithplates cannot verify its effect.
- `performed` requires a description and suppresses that dialect's delta.
  It neither updates migration history nor clears a drift check. Use it
  only if the change and any history reconciliation are already complete.
  An omitted dialect still requires a safe automatic plan.
- Keep historical annotations at their original versions. Split unrelated
  changes into separate revisions if they need independent rollout.

## SQL database service codegen

The [Python SQL deck](../../templates/python/src/db/outputs.json) combines
shared entries with the `sqlite` and `postgres` variants enabled in
`python.sql`. Generated SQL models use dataclasses with explicit JSON mapping
helpers. [Python HTTP models](http-plugin.md) use Pydantic.

Paths are **namespace-aware**: artifacts land under `<sourceOutputDir>/<smithy namespace path>/…` (and the matching test root). Placeholders such as `{{smithyNamespaceDir}}` and `{{serviceModuleName}}` come from the language naming strategy. See [Configuration — Namespace-aware layout](configuration.md#namespace-aware-layout).

| Artifact (relative to `sourceOutputDir` / `testOutputDir`) | Pipeline stage | Deck id / notes |
|------------------------------------------------------------|----------------|-----------------|
| `{{smithyNamespaceDir}}/models/{{serviceModuleName}}_models.py` | Target language query models | `python.sql.db.models` |
| `{{smithyNamespaceDir}}/<enum_file_name>.py` | Python `StrEnum` / `IntEnum` for referenced Smithy `enum` / `intEnum` shapes | [Bundled enum generation](custom-templates.md#sql-enum-side-path) runs separately from the deck |
| `{{smithyNamespaceDir}}/{{serviceModuleName}}_protocol.py` | Target language interfaces | `python.sql.db.service_protocol` |
| `{{smithyNamespaceDir}}/<dialect>/{{serviceModuleName}}_<driver>.py` | Dialect-specific implementations | `python.sql.db.sqlite.service` / `python.sql.db.postgres.service` |
| `{{smithyNamespaceDir}}/<dialect>/<dialect or driver>_migrations.py` | Creates `_smithplates_migrations`, validates the schema hash and applies the [initial migration](limitations.md#migrations) | `python.sql.db.sqlite.migrations_service` / `python.sql.db.postgres.migrations_service` |
| `{{smithyNamespaceDir}}/<dialect>/*_transaction_run.py` | Shared transaction helpers | `python.sql.db.sqlite.transaction_run` / `python.sql.db.postgres.transaction_run` |
| `{{smithyNamespaceDir}}/<dialect>/test_{{serviceModuleName}}_derived_sql.py` | Derived-query integration tests | `python.sql.db.*.integration_tests` under `testOutputDir` |
| `conftest.py` | Shared pytest bootstrap under `testOutputDir` | `python.sql.db.tests.conftest` |
| `{{smithyNamespaceDir}}/postgres/stubs/testcontainers/postgres.pyi` | Bundled mypy stubs for `testcontainers.postgres.PostgresContainer` | `python.sql.db.postgres.testcontainers_stub` (add that stubs dir to `mypy_path`) |

Bundled Askama sources: [models and protocols](../../rust/generator/templates/sql_models/),
[repositories](../../rust/generator/templates/sql_repo/) and
[migrations, transactions and tests](../../rust/generator/templates/sql_support/).
Keep the root `tests/conftest.py` when syncing generated tests.

`dialect` selects SQLite (`?` placeholders in generated Python) or Postgres (`%s` placeholders in generated Python service implementations). Build-time migration files contain dialect DDL. Generated column definitions include an `FK -> table (column)` comment for foreign-key columns. Postgres migrations emit foreign-key constraints as trailing `ALTER TABLE ... ADD CONSTRAINT` statements after table and index creation; SQLite migrations keep foreign keys inline in `CREATE TABLE` because SQLite cannot add table constraints after creation.

### Python row mapping (Postgres vs SQLite)

Generated Postgres (`*_psycopg.py`) implementations set **per-cursor** row factories (`class_row`, `dict_row`) on `psycopg.AsyncConnection.cursor(...)`. Each fetch is isolated to that cursor, so concurrent coroutines can share a connection safely.

Generated SQLite (`*_aiosqlite.py`) implementations use **mapper-style** row factories instead of assigning `connection.row_factory`. After `fetchone()` returns the default tuple row, codegen maps rows in-process—for example `_Widget_row_factory(cursor, row)` for scalar `selectOne`, or `_as_sqlite_named_row(cursor, row)` (a column-name `dict`) before column-keyed readers for JSON structures. The dict mapper avoids `sqlite3.Row(cursor, row)`, which requires a stdlib `sqlite3.Cursor` and does not accept `aiosqlite` cursors.

SQLite’s stdlib API only supports `row_factory` on the **connection**. Temporarily swapping it in async code is unsafe when multiple coroutines share one `aiosqlite.Connection`: a task can `await` between `execute` and `fetchone` while another task changes or restores `row_factory`, producing mis-typed rows or clobbering another task’s setting. Mapper-style factories keep the ergonomics of row factories without mutating shared connection state.

### Optional `transaction` parameter

Every generated service method ends with a keyword-only `transaction` parameter (default `None`). The shared `{{serviceModuleName}}_protocol.py` is generic over a type parameter `T` (`class {{serviceClassName}}ServiceProtocol(Protocol[T])`) and declares `transaction: T | None`. Each dialect implementation binds `T` to that backend’s transaction handle type and implements the protocol as `{{serviceClassName}}ServiceProtocol[{{transactionTypeName}}]`:

| Dialect | `T` (transaction handle) | Pass when joining an outer transaction | Auto transaction when `None` |
|---------|--------------------------|----------------------------------------|------------------------------|
| Postgres (`*_psycopg.py`) | `psycopg.AsyncTransaction` | `psycopg.AsyncTransaction` from `async with connection.transaction() as tx:` (SQL still runs on `self._connection`; the handle signals an open transaction on that connection) | `psycopg_transaction_run.run` wraps the method `execute` lambda in `self._connection.transaction()` when `transaction` is `None` |
| SQLite (`*_aiosqlite.py`) | `aiosqlite.Connection` | Pass the connection after `await connection.execute("BEGIN")`; the caller commits or rolls back | `sqlite_transaction_run.run` issues `BEGIN` → `execute(conn)` → `commit` (or `rollback` on error) when `transaction` is `None` |

Pass the same transaction handle into multiple service calls to run them atomically. When `transaction` is omitted, each method still wraps its SQL in a single-operation transaction.

Generated `test_*_derived_sql.py` integration tests exercise this: `test_derived_sql_methods_transaction_commit` runs insert + select-one inside a caller-managed transaction and asserts rows persist after commit; `test_derived_sql_methods_transaction_rollback` asserts a rolled-back insert is not visible.

## Full reference

See the [trait models](../../rust/traits/models/), [Petstore database model](../../example/petstore-smithy-spec/petstore/db/),
[SQL template context](rust-custom-templates.md#variables-and-fields) and
[Python test commands](examples.md#typical-workflow).

## Configuration

Save this as `settings.json` and [run the generator](rust-run.md):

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

To package `ServerDb` and `RunnerDb` separately, use these
[output entries](configuration.md#output-entry-fields) under `python.sql`:

```json
{
  "outputs": [
    {
      "services": ["ServerDb"],
      "sourceOutputDir": "server/src/generated",
      "testOutputDir": "server/tests"
    },
    {
      "services": ["RunnerDb"],
      "sourceOutputDir": "runner/src/generated",
      "testOutputDir": "runner/tests"
    }
  ]
}
```

Both repositories share the initial schema. [Run `SqliteMigrationService`](getting-started.md#minimal-sql-wiring-python)
with the directory containing `v1_initial_schema.sql`.
The default service applies only the initial migration.

See [SQL settings](configuration.md#sql-settings) or [combine SQL and HTTP](integration.md).

## Python UUID values

`@sqlUuid` on a string shape or member and `@sqlAutoUuid` on a member
produce `uuid.UUID` values. Named types keep aliases such as
`AccountId = uuid.UUID`. The same mapping applies to foreign keys,
joined rows and derived insert results, including a `String` field in
an output structure that returns a UUID column. Reusing that structure as
an operation input preserves the inferred UUID parameters in the service
protocol. `@sqlUpdate` inputs inherit UUIDs from matching table members.
In `@sqlDeriveSelect` protocols, equality predicates bind input members
to the referenced columns, even when their names differ. Use separate
structures if one field would bind to both UUID and text columns.
Other text IDs remain `str` unless they reference a UUID column.
Use a string target for a foreign key to a UUID column in Python SQL.
Java-only [JPA associations](java-jpa.md) can target the entity directly.

Leave an insert result field optional when its UUID column or JSON column
containing UUIDs is nullable. This rule is independent of `@sparse`.
Use Python identifiers for UUID aliases. Generation rejects keywords and
names reserved by generated code, including `str`, `list`, `Protocol` and
`TypeVar`. Keep module metadata names such as `__name__`, generated
helper names and repository method names free. The same restrictions apply
to aliases inherited through foreign keys. Repositories import UUID aliases
only for method and collection helper annotations. Aliases used only inside
JSON structures or unions stay in the model module. Imported models must
leave UUID codec dependencies such as `str` and `isinstance` available. PostgreSQL
repositories that bind epoch seconds also need `round`. If a union variant
shares a name with a private UUID helper, the generator appends underscores
to the helper name until it is unique.

Pass `uuid.uuid4()` to generate a value in Python, or parse incoming text
with `uuid.UUID(text)` and handle `ValueError`. Omit database-generated
keys from inserts. Repository methods reject strings for UUID arguments
with `TypeError`; use `None` for a nullable column. At an HTTP boundary,
convert the returned UUID to text with `str(value)`.

PostgreSQL uses Psycopg's native UUID adapter. SQLite binds lowercase,
hyphenated text. SQLite compares TEXT keys literally, so even valid uppercase
or unhyphenated UUIDs can miss lookups. **Before upgrading**, check existing
UUID columns for invalid values and for distinct keys that normalize to the
same `str(uuid.UUID(text))`. Resolve collisions first, then canonicalize keys
and all dependent references together in one migration. Use SQL `NULL` for
missing UUIDs. The Python Petstore example converts its old empty `owner_id`
values to `NULL` on startup.

Typed JSON fields store UUIDs as strings. A map with a UUID key accepts
`uuid.UUID` keys in Python and stores their canonical text as JSON object
keys. Repository readers and union validators raise `ValueError` if distinct
keys decode to the same UUID, for example when only the letter case differs.
Sparse lists and maps preserve `None` elements and values. A `RETURNING`
collection must match the column's UUID keys, values, nesting and sparsity.
When an insert result also serves
as a table or JSON structure, declare matching UUID fields or use separate
shapes. Generation rejects conflicting inferred and declared types. Generated
lifecycle tests require a single primary key returned by the insert.
Repository methods also support composite keys and other insert projections.

## Ordered migrations

Set `"migrationEngine": {"enabled": true}` under `python.sql` with the bundled
deck. For each selected `@sqlService` namespace, Smithplates copies
`_migration_engine.py` and replaces each enabled dialect's runner at its usual
import path. Keep these files together. The setting leaves generated DDL unchanged.

1. Start with an empty SQLite database or an empty PostgreSQL schema. The
   default runner's three-column history is incompatible. For an existing
   installation, keep the default runner or migrate data to a freshly
   initialized database after testing the transfer.
2. Copy the first release's `v1_initial_schema.sql` from each
   `migrationLocation` into a dedicated, version-controlled directory per
   dialect. Keep that copy unchanged when rebuilding the full schema. Add
   forward SQL files such as `v2_add_label.sql` and `v10_index_label.sql`,
   or copy each [model diff](#forward-migrations) from `upgrades/<dialect>/`.
3. Deploy the entire directory. At startup, before repository calls, pass
   its path to `migrate_all()` on a dedicated idle connection. For example,
   with Smithy namespace `records` and the default root:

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

To use both features, add `"migrationEngine": {"enabled": true}` beside
`migrationDiff` in the [forward migration example](#forward-migrations).
For revision 2, deploy `migrations/sqlite/v1_initial_schema.sql` from the
first release and copy `out/upgrades/sqlite/v0000000002_model_diff.sql`
into `migrations/sqlite/`. Do the same for PostgreSQL. On a new database,
the runner executes both files. On a database initialized with the first
file, it applies only the second. A manual `up` recipe follows the same
path. `performed` emits no file and cannot authorize a live schema change;
use `up` for revisions the engine must apply or replay.

Use `aiosqlite>=0.22` with SQLite 3.33+ or Psycopg 3 with PL/pgSQL.
Use default tuple rows. SQLite uses `main`, enables foreign keys during
migrations and installs a temporary authorizer; use a connection without
an existing authorizer. PostgreSQL uses `current_schema()` and standard
conforming strings. Each transaction uses UTC, ISO/MDY dates, `postgres`
interval style, hex byte strings, `extra_float_digits = 3` and default
identifier quoting to keep catalog text stable across connections.
Keep all DDL in that schema. Only deploy trusted, transactional UTF-8 SQL;
omit transaction commands, session changes and client directives.

`list_migration_files()` selects top-level `.sql` files (extension case
insensitive), ignoring subdirectories and other extensions. The initial
schema runs first when present. Remaining names sort case-sensitively with
digit runs compared numerically and the exact name breaking ties. Empty or
missing directories fail. `migrate_next()` applies one file and returns
`True`, or `False` when current.

Each step locks out other runners, checks the applied prefix, and compares
the live schema with the last recorded SHA-256 hash, even on a no-op run.
The file and its `_smithplates_migrations` row commit together. Rows store
position, filename (`version`), SHA-256 of the original bytes, resulting
schema hash and application time. If a step fails, earlier steps stay
committed. Fix the pending file and retry. Missing, changed or reordered
applied files and schema drift raise `ValueError`. Restore the original files
or investigate and reverse the out-of-band DDL before retrying.

The expected schema comes from executing the baseline and subsequent files.
The engine hashes sorted catalog records, excluding its history table:

- SQLite: stored SQL for tables, indexes, views and triggers.
- PostgreSQL: relations, partitions, columns, defaults, constraints, indexes, views,
  triggers, sequence definitions and owning columns, and enum labels in the selected schema.

Row data, current sequence values, grants and function bodies are outside
the check. Restrict writes to history and prevent concurrent manual DDL.
Catalog text can change across database upgrades; verify on a copy first.

## Python JSON value mapping

Named scalars use the same Python types and codecs as their Smithy primitives,
including inside structures, unions, lists and maps. For example, a constrained
`string Label` maps to `str`. Enums and named UUID columns retain their names.

Python SQL `@sqlJson` lists and maps use native Psycopg JSONB values on PostgreSQL
and JSON text on SQLite. Nested structures, unions, lists, and maps receive
transitive dump/read helpers; nullable members and nullable columns retain `None`.
Timestamps use ISO-8601 strings, decimals use exact decimal strings, and blobs use
hexadecimal strings inside JSON, reconstructed as `datetime`, `Decimal`, and
`bytes` on reads. Empty collections remain distinct from SQL NULL.

### Decoded union columns

For custom queries, call `validate_<union>` in the generated service models
module before constructing a row. For example, `JobRepository` with an
`@sqlJson` column `action: Action` generates `validate_action`:

```python
import json

from generated.example.models import job_repository_models as models
from pydantic import TypeAdapter

decoded = json.loads('{"copy": {"source": "input.txt"}}')
job = models.Job(id="job-1", action=models.validate_action(decoded))
assert TypeAdapter(models.Job).dump_python(job, mode="json")["action"] == decoded
```

Pass an already decoded mapping directly. The helper constructs the variant
and nested dataclasses using the same JSON conversions as SQLite and
PostgreSQL. It raises `ValueError` unless exactly one known member is present.
Additional unknown keys are ignored. As in repository reads, supply all
structure fields, using `None` for nulls. Scalar constraints are unchecked.
For a `cancel: Unit` variant, `{"cancel": {}}` becomes `cancel=None`.
Repository writes restore `{}`; Pydantic's default JSON dump emits `null`.
For operation inputs and outputs, JSON readers convert scalar `epoch-seconds`
fields from numbers or ISO timestamps to `float`. A derived SQL select returns
those columns as `datetime`. Tables used as both operation models and union
payloads annotate those fields as `float | datetime`. You can put that row directly into a union:
repository JSON writes accept both representations and store UTC ISO timestamps.
Naive datetimes are treated as UTC.
Generation rejects model names that shadow validators or their dependencies.
Each service package includes the enums needed by its union validators,
including those declared in other namespaces. Enum modules named `models`
or matching an enabled dialect (`sqlite` or `postgres`) receive an `_enum`
suffix to keep those packages importable. Python keywords in module paths receive a trailing
underscore. Payloads and generated variants must have distinct Python names.
Sparse lists and maps preserve
`None` elements and values. When removing `@sparse` from a stored union
payload, [review the migration](#manual-revisions) and handle existing
JSON nulls before switching readers.
The helper itself needs neither Pydantic nor a database driver.
