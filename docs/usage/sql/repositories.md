# Use generated Python repositories

The examples use [Petstore](../../../example/petstore-smithy-spec/petstore/db/database.smithy)
and the [SQL settings](../sql-plugin.md#configuration). Put `out/src`, the
parent of `generated/`, on `PYTHONPATH`.

[Call a repository](#call-a-repository) · [Group calls](#group-calls-in-one-transaction) ·
[Pass UUIDs](#python-uuid-values) · [Read JSON](#python-json-value-mapping) ·
[Run tests](#run-the-generated-tests)

## Call a repository

Use Python 3.12+ and the driver for your database. [Apply migrations](migrations.md)
first and keep the connection open for the repository's lifetime.

| Database | Connection and implementation |
| --- | --- |
| SQLite | Pass an `aiosqlite.Connection` to [`OrderRepositoryAiosqliteService`](../../../example/python/src/generated/petstore/db/sqlite/order_repository_aiosqlite.py). Enable `PRAGMA foreign_keys = ON` per connection before starting transactions. `RETURNING` needs SQLite 3.35+; managed epoch timestamps use `unixepoch('subsec')` (3.42+). |
| PostgreSQL | Pass a Psycopg 3 `psycopg.AsyncConnection` to [`OrderRepositoryPsycopgService`](../../../example/python/src/generated/petstore/db/postgres/order_repository_psycopg.py). `TIMESTAMPTZ` returns aware datetimes; the session time zone affects the displayed offset. |

Keep tuple rows for SQLite; the repository maps them without changing
`connection.row_factory`. Psycopg sets `class_row` or `dict_row` per cursor.
Read `*_protocol.py` for argument and return types. Pass derived fields
individually, including `None` for SQL nulls. Omit generated fields on insert.

**Python fragment** using the [order protocol](../../../example/python/src/generated/petstore/db/order_repository_protocol.py)
inside an async function with a migrated, disposable SQLite `connection`:

```python
from generated.petstore.db.order_priority import OrderPriority
from generated.petstore.db.order_status import OrderStatus
from generated.petstore.db.sqlite.order_repository_aiosqlite import OrderRepositoryAiosqliteService

repo = OrderRepositoryAiosqliteService(connection)
created = await repo.create_order_record(
    label="sample", status=OrderStatus.PLACED, priority=OrderPriority.NORMAL
)
order = await repo.get_order_record(id=created.id)
assert order is not None and order.label == "sample"
assert order.order_lines == []
```

`created.id` is a UUID. A missing order returns `None`; an order without
lines returns an empty list for the [reverse join](../sql-plugin.md#fetch-related-rows).
Check the Boolean member on update and delete results: `False` means
no row matched.

## Group calls in one transaction

The keyword-only `transaction` defaults to `None`, wrapping **one call**.
For an atomic pair of inserts, pass the handle to **both** calls. Keep
independent transactions on separate connections. These async fragments
use the enums above.

**SQLite:** by default each call starts `BEGIN`, commits on success and
rolls back on exceptions. With a handle, SQL runs on the supplied connection.
You own commit and rollback:

```python
await connection.execute("BEGIN")
try:
    for label in ("first", "second"):
        await repo.create_order_record(
            label=label, status=OrderStatus.PLACED, priority=OrderPriority.NORMAL,
            transaction=connection,
        )
    await connection.commit()
except BaseException:
    await connection.rollback()
    raise
```

**PostgreSQL:** the default `connection.transaction()` can be a savepoint
inside another transaction. Passing an `AsyncTransaction` suppresses that
wrapper but **doesn't redirect SQL**. Use the repository's own connection:

```python
from generated.petstore.db.postgres.order_repository_psycopg import OrderRepositoryPsycopgService

repo = OrderRepositoryPsycopgService(connection)
async with connection.transaction() as tx:
    for label in ("first", "second"):
        await repo.create_order_record(
            label=label, status=OrderStatus.PLACED, priority=OrderPriority.NORMAL,
            transaction=tx,
        )
```

On a fresh test database, check `SELECT label FROM orders ORDER BY label`
for both labels after commit. Repeat on an empty database with an exception
after the first insert. Neither label should remain. Let exceptions reach
the transaction owner. See [Python OpenTelemetry](../python-opentelemetry.md)
for tracing.

## Python UUID values

Use `uuid.UUID` for `@sqlUuid` string shapes or members, `@sqlAutoUuid`
and references to UUID columns. Use string targets for Python references.
Names alone don't imply UUIDs: a named UUID stays an alias such as
`AccountId = uuid.UUID`; other text IDs stay `str`.

- Generate caller-owned IDs with `uuid.uuid4()`. Parse incoming text with
  `uuid.UUID(text)` and handle `ValueError`. Passing a string to a UUID
  binding raises `TypeError`. Convert with `str(value)` at the HTTP boundary.
  [Check existing SQLite IDs](migrations.md#check-stored-values) before
  upgrading. Psycopg adapts UUIDs natively.
- Joined rows, insert results and reused inputs inherit UUID types.
  `@sqlUpdate` matches members by name; `@sqlDeriveSelect` equality
  predicates infer types across names. Use separate shapes for conflicting
  text and UUID uses.
- For `RETURNING`, keep nullable UUID and UUID-containing JSON columns
  optional. Match collection keys, values, nesting and `@sparse` exactly.
  Declare matching UUIDs if a result is also a table or JSON payload.
  Conflicting declarations and inferred types fail generation.
- Import aliases from the models module, especially those used only in
  JSON. Use valid identifiers. Avoid keywords, method names, module
  attributes like `__name__`, generated helpers, `Protocol`, `TypeVar`
  and built-ins like `str`, `list`, `isinstance` and `round`.

## Python JSON value mapping

Use `Document` for untyped JSON. For typed values, put `@sqlJson` on a
table member targeting a structure, union, list or string-keyed map.
Collections can nest but can't be recursive. SQLite stores text; Psycopg
binds JSONB with `Jsonb`.

| Python value | Stored JSON |
| --- | --- |
| `datetime`, `Decimal`, `bytes` | ISO-8601, exact decimal and hexadecimal strings, respectively |
| UUID value or map key | Canonical UUID string. Distinct keys decoding to the same UUID raise `ValueError`. |
| Empty list or map | `[]` or `{}`. An absent nullable collection stays SQL `NULL`, not a JSON `null` document. |
| `None` element or map value | JSON `null` in a `@sparse` collection. [Migrate existing nulls](migrations.md#check-stored-values) before removing `@sparse`. |

Named scalars use primitive codecs. Enums and named UUIDs retain their
names. For scalar `epoch-seconds` in operation inputs and outputs, JSON
readers convert numbers or ISO timestamps to `float`. Derived selects
return those columns as `datetime`. A table also used as a union payload
can expose `float | datetime`. JSON writes accept both and store UTC ISO
timestamps, treating naive datetimes as UTC.

### Decoded union columns

If you decode JSON yourself, pass a mapping to `validate_<union>` in
the [service models module](../../../example/python/src/generated/petstore/db/models/order_repository_models.py).
The helper constructs nested dataclasses without Pydantic or a driver:

```python
from generated.petstore.db.models import order_repository_models as models

state = models.validate_fulfillment_state({"pending": "packed"})
assert isinstance(state, models.FulfillmentStatePending)
assert state.pending == "packed"
```

Supply exactly one **known** variant or expect `ValueError`. Extra unknown
keys are ignored. Supply every structure field, including `None` for nulls.
The helper doesn't enforce scalar constraints. For `cancel: Unit`,
`{"cancel": {}}` becomes `cancel=None`. Repository writes restore `{}`;
Pydantic's default JSON dump emits `null`.

Keep payload, variant and validator names distinct. Service packages include
enums from other namespaces when validators need them. Enum modules named
`models` or matching an enabled dialect get `_enum`; Python keywords in
module paths get a trailing underscore.

## Run the generated tests

For tests, install pytest, pytest-asyncio and both drivers. Keep the generated
`out/tests/conftest.py`: it imports Psycopg even for SQLite. Keep your own
fixtures separate. Run from the project root with the snapshots in
`out/db/migrations/`:

```sh
PYTHONPATH=out/src python -m pytest out/tests/petstore/db/sqlite
```

**PostgreSQL tests create and drop a database per module.** Use Docker
with Testcontainers, or set `SMITHPLATES_TEST_POSTGRES_DSN` for a
**dedicated test server** whose test role can create and drop databases.
The fixture connects through the DSN but migrates only the disposable
database, not the one named in the DSN.

```sh
PYTHONPATH=out/src python -m pytest out/tests/petstore/db/postgres
```

Expect lifecycle, commit and rollback cases in `test_*_derived_sql.py`.
Each service needs a derived insert returning the single primary key
and a select-one for the same table. Tests cover one eligible table per
service, including update/delete when available. Add cases for other
tables, composite keys, alternate insert projections and custom queries.
For strict mypy, add the generated `postgres/stubs` directory to `mypy_path`
for the Testcontainers stub.
