from asyncio import CancelledError
from contextlib import contextmanager
from functools import cache
from os import environ
from pathlib import Path

import aiosqlite
import psycopg
import pytest
from opentelemetry import trace
from opentelemetry.sdk.metrics import MeterProvider
from opentelemetry.sdk.metrics.export import InMemoryMetricReader
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.sampling import ALWAYS_OFF


@pytest.fixture
def reader():
    reader = InMemoryMetricReader()
    provider = MeterProvider(metric_readers=[reader])
    try:
        yield reader, provider
    finally:
        provider.shutdown()


@pytest.fixture
def runtime(reader, monkeypatch):
    monkeypatch.syspath_prepend(str(Path(__file__).resolve().parents[3]))
    from templates.python.src.db.telemetry import _otel_db_metrics

    _, provider = reader
    monkeypatch.setattr(_otel_db_metrics, "metrics", provider)
    monkeypatch.setattr(_otel_db_metrics, "_instruments", cache(_otel_db_metrics._Instruments))
    return _otel_db_metrics


def measurements(reader, attributes):
    result = {}
    for resource in reader.get_metrics_data().resource_metrics:
        for scope in resource.scope_metrics:
            assert scope.scope.name == "smithplates.db"
            for metric in scope.metrics:
                assert metric.name not in result
                (point,) = metric.data.data_points
                assert point.attributes == attributes
                if hasattr(point, "count"):
                    assert point.count == 1
                    value = point.sum
                else:
                    value = point.value
                result[metric.name] = (metric.unit, value)
    return result


@pytest.fixture(params=["sqlite", "postgresql"])
def identity(request):
    return {"db.system.name": request.param, "smithplates.repository": "RecordRepository"}


@pytest.fixture(params=["metrics-only", "unsampled"])
def sampling(request):
    if request.param == "metrics-only":
        yield False
        return
    provider = TracerProvider(sampler=ALWAYS_OFF)
    try:
        with provider.get_tracer("test").start_as_current_span("parent") as span:
            assert not span.is_recording()
            yield True
    finally:
        provider.shutdown()


@pytest.mark.parametrize(
    "outcome,returned,affected,rows",
    [
        ("success", 0, None, {"returned": 0}),
        ("success", 3, None, {"returned": 3}),
        ("success", None, 0, {"affected": 0}),
        ("success", 1, 1, {"returned": 1, "affected": 1}),
        ("success", 1, -1, {"returned": 1}),
        ("error", None, None, {}),
        ("cancelled", None, None, {}),
    ],
)
def test_operation(runtime, reader, identity, sampling, outcome, returned, affected, rows):
    attributes = {**identity, "smithplates.operation": "ReadRecord"}
    runtime.operation(attributes.copy(), 0.125, outcome, returned, affected)
    expected = {
        "db.client.operation.duration": ("s", 0.125),
        "smithplates.db.operations": ("{operation}", 1),
        **{f"smithplates.db.rows.{name}": ("{row}", value) for name, value in rows.items()},
    }
    if outcome == "error":
        expected["smithplates.db.errors"] = ("{error}", 1)
    assert measurements(reader[0], {**attributes, "smithplates.outcome": outcome}) == expected


@pytest.mark.parametrize(
    "outcome,committed,rolled_back,counter",
    [
        ("committed", True, False, "commits"),
        ("rolled_back", False, True, "rollbacks"),
        ("commit_failed", False, True, "rollbacks"),
        ("commit_failed", False, False, None),
        ("begin_failed", False, False, None),
        ("rollback_failed", False, False, None),
        ("savepoint", False, False, None),
        ("unknown", False, False, None),
    ],
)
def test_transaction(runtime, reader, identity, outcome, committed, rolled_back, counter):
    runtime.transaction(identity.copy(), 0.25, outcome, committed, rolled_back)
    expected = {"smithplates.db.transaction.duration": ("s", 0.25)}
    if counter:
        expected[f"smithplates.db.transaction.{counter}"] = ("{transaction}", 1)
    assert measurements(reader[0], {**identity, "smithplates.outcome": outcome}) == expected


@pytest.fixture(scope="module")
def postgres_url():
    if dsn := environ.get("SMITHPLATES_TEST_POSTGRES_DSN"):
        yield dsn
        return
    from testcontainers.community.postgres import PostgresContainer

    with PostgresContainer("postgres:16-alpine", driver=None) as postgres:
        yield postgres.get_connection_url()


@pytest.fixture
async def repository(identity, generated_root, request):
    if identity["db.system.name"] == "sqlite":
        from generated.fixture.db.sqlite.record_repository_aiosqlite import RecordRepositoryAiosqliteService

        async with aiosqlite.connect(":memory:") as connection:
            await connection.execute((generated_root / "db/migrations/sqlite/v1_initial_schema.sql").read_text())
            yield RecordRepositoryAiosqliteService(connection), connection
    else:
        from generated.fixture.db.postgres.record_repository_psycopg import RecordRepositoryPsycopgService

        url = request.getfixturevalue("postgres_url")
        async with await psycopg.AsyncConnection.connect(url, autocommit=True) as connection:
            ddl = (generated_root / "db/migrations/postgres/v1_initial_schema.sql").read_text()
            await connection.execute(ddl.replace("CREATE TABLE", "CREATE TEMP TABLE"))
            yield RecordRepositoryPsycopgService(connection), connection


def snapshot(telemetry):
    result = {}
    for name in (
        "db.client.operation.duration", "smithplates.db.operations", "smithplates.db.errors",
        "smithplates.db.rows.returned", "smithplates.db.rows.affected",
        "smithplates.db.transaction.duration", "smithplates.db.transaction.commits",
        "smithplates.db.transaction.rollbacks",
    ):
        for point in telemetry.points(name):
            key = name, frozenset(point.attributes.items())
            if hasattr(point, "count"):
                assert point.min >= 0
                result[key] = point.count, point.sum if ".rows." in name else 0
            else:
                result[key] = point.value, 0
    return result


@contextmanager
def observed(telemetry, identity, operation, outcome, transaction, *, returned=None, affected=None):
    before = snapshot(telemetry)
    yield
    actual = {}
    for key, (count, total) in snapshot(telemetry).items():
        previous, subtotal = before.get(key, (0, 0))
        if count != previous:
            actual[key] = count - previous, total - subtotal
    op = frozenset({**identity, "smithplates.operation": operation, "smithplates.outcome": outcome}.items())
    tx = frozenset({"db.system.name": identity["db.system.name"], "smithplates.outcome": transaction}.items())
    expected = {
        ("db.client.operation.duration", op): (1, 0),
        ("smithplates.db.operations", op): (1, 0),
        ("smithplates.db.transaction.duration", tx): (1, 0),
    }
    if outcome == "error":
        expected["smithplates.db.errors", op] = (1, 0)
    if returned is not None:
        expected["smithplates.db.rows.returned", op] = (1, returned)
    if affected is not None:
        expected["smithplates.db.rows.affected", op] = (1, affected)
    if transaction == "committed":
        expected["smithplates.db.transaction.commits", tx] = (1, 0)
    if transaction in ("rolled_back", "commit_failed"):
        expected["smithplates.db.transaction.rollbacks", tx] = (1, 0)
    assert actual == expected


async def test_generated_operations(repository, identity, telemetry, sampling, monkeypatch):
    from generated.smithplates.codegen import _otel_db
    if sampling:
        parent = trace.get_current_span().get_span_context()
        assert parent.is_valid and not parent.trace_flags.sampled
    else:
        # Exercise the metrics-only lifecycle with the shared, fully enabled fixture.
        def without_traces(scope):
            def wrapped(*args, **kwargs):
                kwargs["traces"] = False
                return scope(*args, **kwargs)
            return wrapped

        for name in ("operation", "transaction"):
            monkeypatch.setattr(_otel_db, name, without_traces(getattr(_otel_db, name)))

    service, _ = repository
    with observed(telemetry, identity, "CreateRecord", "success", "committed", returned=1, affected=1):
        record = await service.create_record("private-value")
    with observed(telemetry, identity, "ReadRecord", "success", "committed", returned=1):
        assert (await service.read_record(record.id)).value == "private-value"
    with observed(telemetry, identity, "ReadRecord", "success", "committed", returned=0):
        assert await service.read_record(-12345) is None
    with observed(telemetry, identity, "CreateRecord", "error", "rolled_back"):
        with pytest.raises((aiosqlite.IntegrityError, psycopg.IntegrityError)):
            await service.create_record(None)

    async def cancel(cursor):
        raise CancelledError("private-error")

    cursor = aiosqlite.Cursor if identity["db.system.name"] == "sqlite" else psycopg.AsyncCursor
    monkeypatch.setattr(cursor, "fetchone", cancel)
    with observed(telemetry, identity, "ReadRecord", "cancelled", "rolled_back"):
        with pytest.raises(CancelledError):
            await service.read_record(record.id)
    assert not telemetry.spans()


@pytest.mark.parametrize("identity", ["sqlite"], indirect=True)
async def test_sqlite_completion_failures(repository, identity, telemetry, monkeypatch):
    service, connection = repository

    async def fail():
        raise RuntimeError("private-error")

    monkeypatch.setattr(connection, "commit", fail)
    with observed(telemetry, identity, "ReadRecord", "error", "commit_failed", returned=0):
        with pytest.raises(RuntimeError):
            await service.read_record(1)
    monkeypatch.setattr(connection, "rollback", fail)
    with observed(telemetry, identity, "ReadRecord", "error", "rollback_failed", returned=0):
        with pytest.raises(RuntimeError):
            await service.read_record(1)


@pytest.mark.parametrize("identity", ["postgresql"], indirect=True)
async def test_postgres_nested_and_uncertain_completion(repository, identity, telemetry, monkeypatch):
    from generated.fixture.db.postgres import psycopg_transaction_run

    service, connection = repository
    async with connection.transaction():
        with observed(telemetry, identity, "ReadRecord", "success", "savepoint", returned=0):
            assert await service.read_record(1) is None
    monkeypatch.setattr(psycopg_transaction_run, "_status", lambda _: psycopg.pq.TransactionStatus.UNKNOWN)
    with observed(telemetry, identity, "CreateRecord", "error", "unknown"):
        with pytest.raises(psycopg.IntegrityError):
            await service.create_record(None)
