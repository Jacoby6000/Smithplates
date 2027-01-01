# Trace a SQL generation change

Start with the artifact that changed. A column can have the right SQL type
but the wrong Python binding, or a valid query can lack a driver implementation.
Check each representation before changing a template. This guide covers
the Rust preview; use the [v0.12.1 architecture](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/sql-architecture.md)
for the retired Scala plugin.

## Change map

| Symptom | Start here | Fixture or test |
| --- | --- | --- |
| Wrong column, constraint or table order | [Physical schema](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/schema.rs) and [DDL renderer](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/render.rs) | [Self-reference with a dependent](../../templates/python/tests/sql-self-referential-foreign-key-with-dependent/) |
| Missing or unsafe upgrade | [Change classification](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/diff/changes.rs) | [Diff tests](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/tests/diff.rs) |
| Wrong parameters, join or result cardinality | [Query extraction](https://github.com/Smithplates/smithplates-sql-core/tree/main/src/sql_ir) and [Python statement planning](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_repo/query.rs) | [Transitive joins](../../templates/python/tests/sql-derive-select-one-join-transitive/) |
| Wrong dataclass, protocol or import | [SQL models](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_models.rs) | [Enums](../../templates/python/tests/sql-enums/), [UUID aliases](../../templates/python/tests/sql-custom-uuid-alias-imports/) |
| Broken JSON round trip | [JSON conversions](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_repo/json.rs) and [row readers](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_repo/readers.rs) | [Joined JSON columns](../../templates/python/tests/sql-derive-select-one-join-json-columns/), [nested unions](../../templates/python/tests/sql-json-structs-containing-unions/) |
| Wrong transaction or missing integration test | [Support renderer](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_support.rs) | [Managed CRUD](../../templates/python/tests/sql-derived-crud-auto-managed-columns/) |
| Drift or replay failure | [Ordered migration sources](https://github.com/Smithplates/smithplates-sql-python/tree/main/resources/python/src/db/migrations) | [Three revisions on both drivers](../../templates/python/tests/sql-migration-engine/test_migrations.py) |
| Incorrect entity or association | [JPA mapping](https://github.com/Smithplates/smithplates-jpa-java/blob/main/src/jpa.rs) | [Account, Profile and Membership](../../templates/java/tests/sql-entities/) |

## Pipeline

The [aggregate](../../rust/generator/src/settings.rs) registers the Python and
Java backends with the [SQL settings reader](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/settings.rs).
It validates all language blocks together before generation. Each backend
supplies its defaults and checks. For each configured SQL language, follow the
[SQL planner](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/planner.rs)
from the normalized projection to the artifact map:

1. `sql_ir::extract_with_ddl` returns **two schemas**. It validates physical
   tables even without a dialect and checks annotated queries even outside
   selected services. A service filter can't hide an invalid table or query.
2. `ddl::Schema::migrations` emits snapshots for enabled dialects.
   `Schema::incremental` handles an optional Python diff. Both see all
   projected tables, not a repository's reachable subset.
3. For each output entry, select services, lower reachable shapes and
   expand the deck. Pass the same schemas to the [Python](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/lib.rs)
   or [Java](https://github.com/Smithplates/smithplates-jpa-java/blob/main/src/lib.rs)
   backend. Bind Java entities to physical tables separately.
   Render into the shared artifact map. Reject duplicate planned paths and
   conflicting writes; keep identical artifacts across passes. Let the
   CLI or embedding host publish only after generation succeeds.

### Schema IR

Use `ddl::Schema` for storage and `sql_ir::Schema` for methods. For example,
`Account.id` in the Java fixture is a Smithy `String`, maps to SQL
`account_id`, and uses UUID storage. The [DDL extractor](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/schema.rs)
resolves the physical name, generation, nullability, type, keys and indexes.
The [query catalog](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/sql_ir/catalog.rs) keeps the
member, physical column, target ID and neutral type separately. Check the
[Python type resolver](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_repo/types.rs) as well
when you change either.

### Service and query IR

[`sql_ir::Schema`](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/sql_ir.rs) indexes tables,
services and queries by absolute Smithy ID. The [query extractor](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/sql_ir/queries.rs)
keys a derive trait by operation ID but `@sqlUpdate` by **structure** ID.
Write bindings use Smithy member names. Select expressions resolve to
physical columns and effective aliases. `Query::bound_members` puts update
values before key parameters.

Keep these cases distinct:

- **Table creation versus insertion.** A required foreign key cycle can
  prevent derived inserts even if the database can create both tables.
- **Validation versus implementation.** The [select validator](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/sql_ir/select.rs)
  accepts `@sqlDeriveSelect` with a bind structure and `DerivedStruct`
  output. It has no single `derived_table()` and the Python driver planner
  rejects it. A structure-level `@sqlUpdate` doesn't bind a method by
  operation ID either. Test extraction and driver generation separately.
- **Join direction versus uniqueness.** The [join resolver](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/sql_ir/joins.rs)
  searches earlier joins in reverse order, then the root. It rejects
  ambiguous edges. A forward reference yields one object or an optional
  object. An absent parent propagates through outer joins. A reverse edge
  yields `Many`, even for a unique foreign key. Select-one changes an inner
  join to a left join for `Many` so a parent with no children survives.

## Neutral extraction and planning

After selection, the planner lowers the service and reachable models into
the neutral representation. Keep service-specific interpretation in the
renderers. The [Python SQL deck](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/outputs.json)
uses service bindings for models and protocols and a `once` binding for
the root `conftest.py`. These need no enabled dialect. The `sqlite` and
`postgres` variants add driver files.

The Python SQL backend emits `StrEnum` and `IntEnum` modules separately
via the `sql_models` cache for the bundled deck. Check their paths against
planned files. Call `finish` after merging all outputs, including installed
providers, to detect packages shadowing enum modules. Standalone enums
and Java entities have no service view for `--inspect`. A `.ssp` entry
identifies a bundled renderer, not Scala code to execute.

## DDL renderers

[`Schema::migrations`](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl.rs) writes
`<migrationLocation>/v1_initial_schema.sql` when tables exist. It never
reads the database. Check these invariants when modifying the renderer:

- Unweighted columns retain declaration order before weighted columns.
  Managed timestamps get the last two default weights. Reject duplicate
  weights. A generated integer key declares its primary key inline; don't
  repeat it in a table constraint.
- `render_order` emits dependency levels in deterministic name order.
  Ignore self-references when counting dependencies, **not** when emitting
  constraints. Append unresolved cycles and their dependents in name order.
- SQLite emits foreign keys inside `CREATE TABLE`. PostgreSQL creates
  enum types first, then tables and indexes, then foreign keys with
  `ALTER TABLE`. Reuse these rendering functions for upgrades.

### Forward migrations

Trace [`python.sql.migrationDiff`](../usage/sql-plugin.md#forward-migrations)
through [Python settings validation](https://github.com/Smithplates/smithplates-sql-python/blob/main/settings/src/lib.rs),
[location checks](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/settings.rs),
[baseline loading](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/diff.rs) and
[comparison](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/ddl/diff/changes.rs).

1. Resolve the baseline to a regular file under the project root. Normalize
   it before extraction. Projected ASTs don't record a generator version.
   Apply `baselineStorage` to **both** old storage and old reader semantics:
   `legacy` defaults to one-hop inheritance; `current` follows UUID chains.
   Always extract the new projection with current validation.
2. Match table IDs and member names. Compare physical names, relative
   column order, composite key order, generation, types, nullability,
   references and indexes. Run `reader_changed` for stored JSON and
   foreign keys: identical SQL types can hide incompatible readers.
3. Separate safe additions from changes requiring manual SQL. The
   [SQL IDL](https://github.com/Smithplates/smithplates-sql-core/blob/main/traits/models/smithplates.codegen.sql.smithy)
   and [model validation](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/model.rs) check recipe
   shape. The diff checks one new recipe for the version and an exact
   changed-table set, including additions and removals.
4. For each enabled dialect, `up` replaces the complete revision;
   `performed` suppresses the file without touching history. Unspecified
   dialects still require a safe plan. Keep revision paths separate from
   snapshots and subject to normal path and collision checks. Don't
   publish one dialect if another fails.

Test an automatic addition, its unsafe counterpart and both storage modes.
Include a no-change case. A documented removal of the final table can
leave neither a snapshot nor a forward file.

## Query renderers

Trace `GetOrderRecord` from the [Petstore model](../../example/petstore-smithy-spec/petstore/db/database.smithy)
to the [protocol](../../example/python/src/generated/petstore/db/order_repository_protocol.py)
and [SQLite method](../../example/python/src/generated/petstore/db/sqlite/order_repository_aiosqlite.py).
`OrderLine.order_id` points to `Order.id`, so the IR records `Many`. The
protocol declares `order_lines: list[OrderLine]`. The driver selects aliased
columns and checks for a missing joined key before adding a child. Test
an empty list separately from a missing order.

- [Protocol planning](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_models/operations.rs)
  and [driver planning](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_repo/query.rs) must
  agree on parameters, joined fields, result types and `Query::Insert.returning`.
  Scalar inserts choose the first matching key in declaration order even
  when `@sqlColumnIndex` changes binding order. A one-field structure
  still returns a model.
- Keep `DerivedStruct` input checks on insert, update, delete and select-one.
  Driver code binds `?` for SQLite and `%s` for PostgreSQL. Check both the
  statement and its argument order. Map SQLite tuples after fetching;
  choose Psycopg row factories per cursor, not by mutating a shared connection.

### Keep UUID annotations and codecs consistent

`ddl::UuidSources` caches the terminal UUID source or its absence for each
chain. Keep the immediate constraint target and one-hop storage for
non-UUID types. Share the projection's cache with Python bindings, test
values and diff checks; distinguish member traits from target traits.

- [Shape projections](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_models/shapes.rs) infer
  structured insert results, `@sqlUpdate` inputs and select predicate
  types for both dataclasses and protocols. Check UUID nullability on
  returned values. `validate_json_outputs` rejects an inferred UUID that
  would use a string codec when the same field appears in JSON.
- `Type::sql_name` distinguishes UUID map keys and collection values from
  text, even for an alias named `String`. Reuse
  [the UUID key helper](https://github.com/Smithplates/smithplates-sql-python/blob/main/templates/sql_repo/uuid_keys.py.askama)
  in repository readers and union validators. Detect normalized duplicate
  keys before converting values.
- Cache reserved names once per generation. Use the [shared naming helpers](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/strategy.rs)
  for declarations and references. `SqlView` also reserves service method
  names and appends underscores to avoid private helper collisions. Reuse
  model definitions only when UUID module bindings match.

## Service renderer

Keep `validate_<union>` in the service models module. Collect nested
helpers from unions themselves: a caller can validate a decoded mapping
without a dialect, select operation or driver. Share the discriminator
and conversion expressions with repository readers. Keep bind and dump
helpers in the driver modules.

For transactions and tests, follow [sql_support](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_support.rs)
into the [Askama sources](https://github.com/Smithplates/smithplates-sql-python/tree/main/templates/sql_support).
An explicit SQLite handle supplies the execution connection. An explicit
Psycopg handle skips the wrapper while the repository uses its existing
connection. Test both automatic calls and caller-owned commit and rollback.

### Keep the two migration runners distinct

The [default runner](https://github.com/Smithplates/smithplates-sql-python/blob/main/templates/sql_support/migrations.py.askama)
knows only `v1_initial_schema.sql`. Its history has three columns. Don't
teach it to replay arbitrary files by changing file discovery alone.

When `python.sql.migrationEngine.enabled` is true, the [Python backend](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/policy.rs)
selects the [migration deck](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/migrations/outputs.json).
The [SQL planner](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/deck.rs)
adds it before resolving overrides. Its verbatim driver files replace the default entries by ID.
The shared module orders files and checks the entire applied prefix and
live schema, including no-op runs. A replacement `templateDirectory`
must supply its own runners.

| Driver | Preserve inside each step |
| --- | --- |
| [SQLite](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/migrations/sqlite_migrations.py) | `BEGIN IMMEDIATE`, catalog check, SQLite statement completion rather than splitting on semicolons, temporary authorizer, foreign key check and history write |
| [PostgreSQL](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/migrations/psycopg_migrations.py) | Transaction advisory lock, stable session formats, selected-schema catalog check, PL/pgSQL `EXECUTE` and history write |

Keep each script and history row in one transaction. Exercise replay,
failure, drift and retries on both databases. The migration fixture calls
the CLI for an original snapshot, an inferred column addition and a
manual rename with a backfill. It also checks `performed` separately.

## Java entities

The [Java deck](https://github.com/Smithplates/smithplates-jpa-java/blob/main/resources/java/src/db/outputs.json)
maps `java.sql.entity` to `entity.ssp`. A service filter gates the output
entry, not individual tables. For every active entry the Java backend passes
all physical tables to `jpa::entities`. With no service selector this works
even without a service or dialect. The [entity template](https://github.com/Smithplates/smithplates-jpa-java/blob/main/templates/jpa/entity.java.askama)
receives a typed entity; `{{packageDir}}` follows the resolved Java package.
Check name collisions across entries sharing a source root.

From the repository root, run `./scripts/run-template-golden-tests.sh 'java/*'`.
Then pass the printed `Report:` directory as the first argument to
`scripts/parity/run-harnesses.sh`, followed by `java`. The
[Java harness](../../language-test-harnesses/java/) compiles fresh classes
with `javac --release 17` and Jakarta Persistence 3.2, then checks mappings,
keys and callbacks. It doesn't check live [JDBC bindings](../usage/java-jpa.md#use-the-entities).
The Java fixture isn't a Scala parity baseline.

## Verify a Python SQL change

Run `cargo test --workspace --locked` in the affected SQL repositories.
After [updating the pins](rust-distribution.md#update-provider-pins),
run the [aggregate checks](testing.md#unit-tests). From the aggregate root, run
`./validate --target python/db` to compare generated output and exercise
both dialects. See [database integration coverage](integration-tests.md#coverage)
for prerequisites and single-dialect targets.

If a test is missing, inspect [lifecycle selection](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_support/lifecycle.rs).
The generator chooses one table per service with a single key, an insert
returning that key and a select-one. For [UUID changes](../../templates/python/tests/sql-uuid/),
include hand-written invalid input and stored-value cases. PostgreSQL tests
share a disposable database within a module: remove matching sampled caller
keys or required unique UUIDs before each scenario, not referenced parents.
In [seed generation](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/sql_support/seeds.rs), forward
the sample row through each foreign key and vary unique values by row and
insert/update phase. Two tables can need different numbers of parent rows.
