# Model SQL tables and repository queries

Use `@sqlTable` for SQLite or PostgreSQL schemas. Add `@sqlService` for
async Python repositories. Start with the [SQLite tutorial](../tutorials/sqlite.md)
or [Java entities](java-jpa.md). If you already have data, [plan the
upgrade](sql/migrations.md#forward-migrations) before applying SQL.

## Configuration

| Goal | What to generate |
| --- | --- |
| Create tables | Enable a dialect. Each writes the full `v1_initial_schema.sql` snapshot. No service required. |
| Generate Python models and protocols only | Select services but omit both dialects. Check `models/`, enum modules and `*_protocol.py`. |
| [Call generated repositories](sql/repositories.md) | Select services and enable `sqlite`, `postgres` or both for driver implementations, [transactions](sql/repositories.md#group-calls-in-one-transaction) and [tests](sql/repositories.md#run-the-generated-tests). |
| [Initialize a database](sql/migrations.md#initialize-a-database) | Choose the default or [ordered runner](#ordered-migrations) before applying the first snapshot. |
| [Upgrade a database](#forward-migrations) | Generate a forward diff or [supply SQL](sql/migrations.md#manual-revisions). |

Save `settings.json` for the [CLI](rust-run.md). Use this file for both
dialects or [generate just SQLite](configuration.md#sql-only). Keep both
output directories even for DDL alone.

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

From the project root, use the [projected `model.json`](rust-run.md#run-directly)
and a fresh `out/` to avoid stale files:

```sh
./tools/smithplates --settings settings.json --output out < model.json
```

Check `out/db/migrations/` for `sqlite/v1_initial_schema.sql` and
`postgres/v1_initial_schema.sql`. **Apply a snapshot only to an empty
database.** For an existing schema, keep applied files and [generate a
delta](#forward-migrations). See [dialect path rules](configuration.md#sql-settings).

### Package selected services

Omit `services` to include all repositories. To split packages, give each
[output entry](configuration.md#output-entry-fields) its own directories
and service list, e.g. `"services": ["petstore.db#OrderRepository"]`.
For tests on empty databases, package the snapshots under `db/migrations/`.
Filters select code, **not tables**. Smithplates validates the entire
projection. Use separate projections for separate databases.

## Model tables and keys

Keep [database and HTTP shapes separate](integration.md). Name each table
and mark one or more members `@sqlPrimaryKey` (several for a composite key).
Primary keys, generated columns and `@required` members are non-null;
other columns allow SQL `NULL`.

**Smithy fragment** from [Petstore](../../example/petstore-smithy-spec/petstore/db/database.smithy),
which also defines `Store` and the imports:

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

Insert `name` and an existing store's UUID. `store_id` inherits UUID
storage from `Store.id` despite its `String` target. Read the new category
UUID from `CreateCategoryRecordOutput.id`.

| Task | Member annotation and constraint |
| --- | --- |
| Rename a column | `@sqlColumn(name: "account_id")` changes SQL, not the Smithy member used in operations. |
| Set column order | `@sqlColumnIndex(index: 10)` sets a unique integer weight. Unweighted members come first in declaration order, then weighted members in ascending order. Created and updated timestamps default to 2147483646 and 2147483647. |
| Generate a key | Use `@sqlAutoUuid` on a string or `@sqlAutoIncrement` on a single `Integer` primary key (SQLite `AUTOINCREMENT`, PostgreSQL `GENERATED ALWAYS AS IDENTITY`). |
| Track writes | `@sqlCreatedTimestamp` and `@sqlUpdatedTimestamp` on `Timestamp` default on insert. Generated updates refresh only the latter. Custom updates must refresh it themselves. |
| Index a column | Choose `@sqlIndex` or `@sqlUniqueIndex`, never both. Set `name` to override `idx_<table>_<column>` or `uidx_<table>_<column>`. |
| Reference a row | Set `@sqlForeignKey(references: "namespace#Table")` for a single primary key. To target a specific unique column, set `column` to its exact physical spelling. Add `@sqlUniqueIndex` on the referring member for one-to-one storage. |

Use unquoted, nonreserved names starting with an ASCII letter or `_`,
then ASCII letters, digits or `_`. Keep PostgreSQL identifiers and enum
labels within 63 bytes, allowing room for generated index, constraint and
sequence names. Match non-UUID storage at each foreign key link. A case-only
column match can retain the source type instead of inheriting the target type.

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

Named scalars use the same underlying types. Don't use `http-date`, direct
decimal or floating-point columns, or combine `@sqlUuid` with `@sqlVarchar`
or `@sqlJson`. Use [JSON columns](sql/repositories.md#python-json-value-mapping)
for collections and nested objects. Before converting old PostgreSQL
timestamps, [identify their time zone](sql/migrations.md#check-stored-values).

## Choose a repository query

Give `@sqlService` a nonempty `version` and list at least one operation
directly in `operations`, not via resources. For each derived query, put
one derive trait on the operation, set `targetTable` to the absolute
table shape ID and use `input: DerivedStruct`.

| Operation trait | Arguments and result |
| --- | --- |
| `@sqlDeriveInsert` | Supply all non-generated columns. Name output fields after table members for `RETURNING`. Include the key to read the new row. Don't use `Unit` or `DerivedStruct` as output. |
| `@sqlDeriveSelectOne` | Supply every primary key member. Return the table shape, or `DerivedStruct` **with joins**. A missing row returns `None`. |
| `@sqlDeriveUpdate` | Supply all keys, including generated keys, and all non-key fields except managed timestamps. Require at least one writable field. Return a structure with one `Boolean` member, false if no row matched. |
| `@sqlDeriveDelete` | Supply every key. Return a structure with one `Boolean` member, false if nothing was deleted. |

Use structure outputs with Java Smithy. Even a one-member structure
returns a model. Rust also accepts projected bare `Boolean` update/delete
results and scalar inserts returning the first key matching the output
target in declaration order, regardless of `@sqlColumnIndex`.

Smithplates rejects derived inserts into cycles of non-null foreign keys.
If a reference is optional, insert with `None` and link the rows later.

### Fetch related rows

**Smithy fragment** from [Petstore](../../example/petstore-smithy-spec/petstore/db/database.smithy):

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

- `OrderLine.order_id` points back to `Order`. This reverse join uses a
  left join and returns `order_lines=[]` for an order without lines.
  Reverse joins return lists even when a unique index limits them to one row.
- Forward joins return single objects. Use `type: "left"` to keep rows
  with missing references. The default `inner` can filter them out.
  A missing parent also makes later left-joined objects optional.
- Smithplates derives `ON` from the nearest preceding related table.
  Keep each relationship unambiguous, use distinct `tableAlias` values
  and don't repeat the primary table.

### Write a custom query

Implement partial updates, lists, aggregates and pagination in application
code. An operation declaration alone gives you a protocol method, not SQL.

- `@sqlUpdate(tableRef: "...")` validates a structure containing all keys
  and at least one other table member, excluding managed timestamps. It
  doesn't generate a Python update body.
- `@sqlDeriveSelect` validates a bind-parameter structure, `from` and
  `output: DerivedStruct` with projections, joins, equality predicates,
  grouping, ordering and limits. **Bundled Python drivers reject this trait.**

## Forward migrations

Compare two projected models with `python.sql.migrationDiff`. Match
[`baselineStorage` to the deployed schema](sql/migrations.md#identify-the-baseline-storage),
then [generate and review the upgrade](sql/migrations.md#forward-migrations).
The generator doesn't apply the SQL.

## Ordered migrations

The default runner only applies the initial snapshot. To apply later files,
enable `python.sql.migrationEngine.enabled` **before** initializing an empty
database. [Keep the original snapshot and append revisions](sql/migrations.md#ordered-migrations).

## Python UUID values

Pass `uuid.UUID`, not text, for UUID columns and references. [Check the
Python types](sql/repositories.md#python-uuid-values) and [normalize existing
SQLite IDs](sql/migrations.md#check-stored-values) before upgrading.

## Decoded union columns

For JSON you decode yourself, [call `validate_<union>`](sql/repositories.md#decoded-union-columns)
with a mapping containing exactly one known variant. The helper needs no
database driver.
