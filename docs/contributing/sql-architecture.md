# SQL architecture

Smithplates generates initial migrations for SQLite and PostgreSQL, Python
repository protocols and implementations, migration runners and tests,
and [Java entities](../usage/java-jpa.md).
See the [SQL guide](../usage/sql-plugin.md) for the modeling contract.

## Pipeline

For each configured SQL language, [the planner](../../rust/generator/src/planner.rs)
validates services and derived queries with `sql_ir::extract_with_ddl`, then calls
`ddl::Schema::migrations` on the normalized projection. Both steps precede service
selection. Filtering an output to one repository does not restrict the
schema to that repository's tables.

## Schema IR

[DDL schema extraction](../../rust/generator/src/ddl/schema.rs) resolves
`@sqlTable` structures, physical column names, types, defaults, indexes,
primary keys and foreign keys. It validates tables even if no dialect is
enabled. When changing a column mapping, also check the
[query catalog](../../rust/generator/src/sql_ir/catalog.rs) and
[Python repository types](../../rust/generator/src/sql_repo/types.rs).
Each reads the model for its own purpose.

## Service and query IR

[`sql_ir::Schema`](../../rust/generator/src/sql_ir.rs) indexes tables,
services and queries by absolute Smithy ID. Queries use the operation ID,
or the input structure ID for `@sqlUpdate`. Write bindings use Smithy
member names. Resolved select expressions use physical names and table aliases.

The [query checks](../../rust/generator/src/sql_ir/) cover insert, update,
delete, select-one and select, including join relationships and result
cardinality. A required foreign-key cycle can prevent a derived insert
even when the dialect can create the tables.

## Neutral extraction and planning

For each output entry, the planner lowers the selected services and
reachable shapes, then expands the [Python SQL deck](../../templates/python/src/db/outputs.json).
Shared models, protocols and the root test fixture can be emitted without
a dialect. `sqlite` and `postgres` variants add driver-specific files.
For the bundled Python deck, the planner calls `sql_models::enums` separately
for string and integer enums and checks their paths against planned files.

## Java entities

The [Java deck](../../templates/java/src/db/outputs.json) selects
`entity.ssp`. The planner passes the validated physical tables to
[jpa](../../rust/generator/src/jpa.rs) independently of service jobs.
The [Askama template](../../rust/generator/templates/jpa/entity.java.askama)
uses a typed entity per table. `{{packageDir}}` expands to the Java
package path. Like standalone SQL enums, these jobs have no service view
for `--inspect`.

Run `./scripts/run-template-golden-tests.sh 'java/*'`, then
`scripts/rust-parity/run-harnesses.sh <report-directory> java`.
The harness compiles fresh sources against Jakarta Persistence 3.2 with
`javac --release 17` and checks annotations, keys and lifecycle callbacks.
The Java fixture is separate from the pinned Scala references.

## DDL renderers

[`ddl::Schema::migrations`](../../rust/generator/src/ddl.rs) requires a directory
in each enabled dialect's `migrationLocation`. With tables present it writes
`v1_initial_schema.sql` there. It does not diff an existing database.

- Order tables by dependency level, ignoring self-references. Append the
  remaining cycle members and dependents in deterministic name order.
- [SQLite](../../rust/generator/src/ddl/render.rs) keeps foreign keys inline.
  PostgreSQL creates enum types first, then tables and indexes, then adds
  foreign keys with `ALTER TABLE`.
- `@sqlAutoIncrement` uses SQLite `INTEGER PRIMARY KEY AUTOINCREMENT` or
  PostgreSQL identity syntax. Omit the column from derived inserts and
  avoid repeating its inline primary key in the table constraint.

### Forward migrations

With [`python.sql.migrationDiff`](../usage/sql-plugin.md#forward-migrations),
[`Schema::incremental`](../../rust/generator/src/ddl/diff.rs) loads the old
AST relative to the project root and normalizes both projections. The AST
contains no generator version. `baselineStorage` selects one-hop foreign key
storage (`legacy`, default) or transitive UUID inheritance (`current`) for
both baseline columns and reader comparisons. Always extract the new schema
with current validation. [Change classification](../../rust/generator/src/ddl/diff/changes.rs)
matches absolute table IDs and member names, including resolved column types,
foreign keys and composite key order. Reuse the snapshot renderer for each
DDL fragment. For new SQL features, test both additions and unsafe changes
in [the diff tests](../../rust/generator/src/ddl/tests/diff.rs).

The SQL IDL and `validate_trait` check the manual recipe's shape. The planner
checks its version and changed table set before accepting any dialect script.
All files go through the same relative path and collision checks as snapshots.

## Query renderers

The [Python query planner](../../rust/generator/src/sql_repo/query.rs) uses
the validated SQL IR to build statements and row metadata for derived
insert, select-one, update and delete operations. Both protocols and drivers
use `Query::Insert.returning`: scalar outputs select the first matching key
in declaration order, even when `@sqlColumnIndex` changes binding order.
Single-member structures still return a model. The IR requires
`DerivedStruct` inputs for these operations. The query IR can validate
`@sqlDeriveSelect`, but the Python implementation rejects it. Test both
layers when extending derived queries.

## Service renderer

`sql_models` generates shared types and repository protocols. `sql_repo`
implements the methods with `aiosqlite` or `psycopg`. The generated
[migration service](../../rust/generator/templates/sql_support/migrations.py.askama)
checks the live schema before applying pending migrations and records the
version and schema hash in `_smithplates_migrations`.

For decoded JSON, [the shared mapper](../../rust/generator/src/sql_repo/json.rs)
renders `validate_<union>` in each service models module. Collect nested
helpers from the unions themselves so validation works without a configured
dialect or a derived select. Both drivers use the same discriminator template
and conversion expressions. Keep binding and dump helpers in the repositories.

`python.sql.migrationEngine.enabled` adds the [migration deck](../../templates/python/src/db/migrations/outputs.json)
before override resolution. Its verbatim Python sources replace the two
default runner entries by ID for enabled variants. The shared module orders
files and validates history. SQLite uses `BEGIN IMMEDIATE` and SQLite's
statement completion parser. PostgreSQL takes a transaction advisory lock
and runs each script through PL/pgSQL `EXECUTE`. Each driver reads its own
catalog inside the transaction. Exercise both with the
[migration fixture](../../templates/python/tests/sql-migration-engine/) and
`./validate --target python/db`. The fixture invokes the CLI for three
revisions, then applies the original snapshot, an inferred upgrade and a
manual rename with a backfill. A replacement SQL deck supplies its own
runners through `templateDirectory`.

## Change map

`ddl::UuidSources` caches the terminal UUID source or its absence for
each foreign-key chain. DDL retains the immediate constraint target and
one-hop storage for non-UUID columns. Python models, repository bindings,
generated test values and migration checks share the projection's cache.
`sql_models::shapes::projections` uses the query IR for structured insert
results, `@sqlUpdate` inputs and select predicates. Both protocols and
dataclasses use the same inferred fields. Scalar inserts keep the resolved
primary key. Check UUID nullability only for returned values. Cache UUID
presence by target and check member traits separately. `validate_json_outputs`
uses the same projection as the models to reject an inferred
UUID when the same field would use a JSON string codec. `Type::sql_name`
tags UUIDs in map keys and collection values so an alias named `String`
keeps a distinct codec. `Programs` caches reserved model, union variant and
parameter names once per generation. Use `py_models::variant` for both
declarations and references. `SqlView` also reserves the selected service's
Python method names. Reuse model definitions only when their UUID module
bindings match.
Repository readers and union validators share `uuid_keys.py.askama` to
detect duplicate UUIDs before converting map values.
Both protocols and repository readers use
`sql_ir` join cardinalities. Exercise both drivers with `sql-uuid`, including
its hand-written invalid input and storage tests.

PostgreSQL lifecycle tests share a disposable database. Before each scenario,
the fixture deletes the row matching the sampled caller-supplied UUID
primary key or a required unique UUID column. It keeps referenced parents.
For both drivers, `sql_support::seeds` forwards the sample row through each
foreign key. Derive unique values from that row and the insert/update phase:
tables sharing a parent can require different numbers of seed rows.

| Change | Rust source | Fixture to start with |
| --- | --- | --- |
| Schema order and physical types | [ddl](../../rust/generator/src/ddl/) | `sql-self-referential-foreign-key-with-dependent` |
| Dataclasses, union aliases, enums and protocols | [sql_models](../../rust/generator/src/sql_models.rs) | `sql-enums`, `sql-custom-uuid-alias-imports` |
| Driver parameters, joined rows and JSON readers | [sql_repo](../../rust/generator/src/sql_repo/) | `sql-derive-select-one-join-json-columns` |
| Transactions, migrations and generated pytest suites | [sql_support](../../rust/generator/src/sql_support.rs) | `sql-derived-crud-auto-managed-columns` |

Start with the affected module's Rust tests. Compare the
[Python SQL fixtures](../../templates/python/tests/) for both dialects and
run the [database integration tests](integration-tests.md#coverage) for
changes to SQL, row decoding or migrations.

See the [v0.12.1 SQL architecture](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/sql-architecture.md)
for the previous plugin.
