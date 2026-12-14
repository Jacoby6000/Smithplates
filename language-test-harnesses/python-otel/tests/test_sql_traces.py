import asyncio
import os
from contextlib import asynccontextmanager

import aiosqlite
import psycopg
import pytest
from opentelemetry import trace
from testcontainers.community.postgres import PostgresContainer

from generated.fixture.db.postgres import psycopg_transaction_run
from generated.fixture.db.postgres.record_repository_psycopg import RecordRepositoryPsycopgService
from generated.fixture.db.sqlite import sqlite_transaction_run
from generated.fixture.db.sqlite.record_repository_aiosqlite import RecordRepositoryAiosqliteService

SECRET = "private-bind-and-row"
OUTCOME = "smithplates.db.transaction.outcome"


@pytest.fixture(scope="module")
def postgres_server():
    if dsn := os.environ.get("SMITHPLATES_TEST_POSTGRES_DSN"):
        yield dsn
    else:
        with PostgresContainer("postgres:16-alpine", driver=None) as server:
            yield server.get_connection_url()


@pytest.fixture(params=["sqlite", "postgresql"])
def database(request):
    system = request.param
    dsn = request.getfixturevalue("postgres_server") if system == "postgresql" else None

    @asynccontextmanager
    async def connect():
        if dsn:
            connection = await psycopg.AsyncConnection.connect(dsn, autocommit=True)
            identity = "integer generated always as identity primary key"
            repository = RecordRepositoryPsycopgService(connection)
            runner = psycopg_transaction_run
        else:
            connection = await aiosqlite.connect(":memory:")
            identity = "integer primary key"
            repository = RecordRepositoryAiosqliteService(connection)
            runner = sqlite_transaction_run
        try:
            if not dsn:
                await connection.execute("PRAGMA foreign_keys = ON")
            await connection.execute("CREATE TEMP TABLE allowed (value text primary key)")
            await connection.execute(
                f"CREATE TEMP TABLE records (id {identity}, value text not null unique "
                "references allowed(value) deferrable initially deferred)"
            )
            await connection.execute("INSERT INTO allowed VALUES ('private-bind-and-row')")
            if not dsn:
                await connection.commit()
            yield repository, runner, connection
        finally:
            await connection.close()

    return system, connect


def check_spans(telemetry, system):
    spans = telemetry.spans()
    for span in spans:
        assert span.instrumentation_scope.name == "smithplates.db"
        assert span.kind == trace.SpanKind.CLIENT
        assert span.attributes["db.system.name"] == system
        assert set(span.attributes) <= {
            "db.system.name", "smithplates.repository", "smithplates.operation",
            "smithplates.outcome", OUTCOME, "smithplates.db.transaction.rolled_back", "error.type",
        }
        assert not span.events and not span.status.description
        assert SECRET not in span.to_json()
        if "smithplates.operation" in span.attributes:
            assert span.attributes["smithplates.repository"] == "RecordRepository"
            assert span.attributes["smithplates.operation"] in {"ReadRecord", "CreateRecord"}
            assert span.name == "RecordRepository." + span.attributes["smithplates.operation"]
        else:
            assert span.name == f"{system}.transaction"
    return spans


async def test_standalone_and_grouped(database, telemetry):
    system, connect = database
    async with connect() as (repo, runner, conn):
        assert await repo.read_record(-1) is None
        async with runner.transaction(conn) as tx:
            created = await repo.create_record(SECRET, transaction=tx)
            assert (await repo.read_record(created.id, transaction=tx)).value == SECRET
        assert (await repo.read_record(created.id)).value == SECRET
    empty, write, read, group, after = check_spans(telemetry, system)
    assert empty.parent is group.parent is after.parent is None
    assert len({s.context.trace_id for s in (empty, group, after)}) == 3
    assert write.parent == read.parent == group.context
    assert OUTCOME not in write.attributes and OUTCOME not in read.attributes
    assert all(s.attributes[OUTCOME] == "committed" for s in (empty, group, after))


async def test_isolated_handwritten_parents(database, telemetry):
    system, connect = database
    barrier = asyncio.Barrier(2)

    async def handler():
        async with connect() as (repo, runner, conn):
            with trace.get_tracer("app").start_as_current_span("handler") as parent:
                async with runner.transaction(conn) as tx:
                    await barrier.wait()
                    await repo.read_record(1, transaction=tx)
                assert trace.get_current_span() is parent

    await asyncio.gather(handler(), handler())
    spans = telemetry.spans()
    assert len(spans) == 6
    roots = [s for s in spans if s.name == "handler"]
    assert len({s.context.trace_id for s in roots}) == 2
    for root in roots:
        (group,) = [s for s in spans if s.parent == root.context]
        (read,) = [s for s in spans if s.parent == group.context]
        assert group.name == f"{system}.transaction"
        assert read.name == "RecordRepository.ReadRecord"


async def test_rollback_and_commit_failure(database, telemetry):
    system, connect = database
    async with connect() as (repo, runner, conn):
        parent = trace.get_current_span()
        with pytest.raises((aiosqlite.IntegrityError, psycopg.errors.UniqueViolation)):
            async with runner.transaction(conn) as tx:
                record = await repo.create_record(SECRET, transaction=tx)
                await repo.create_record(SECRET, transaction=tx)
        assert trace.get_current_span() is parent
        assert await repo.read_record(record.id) is None
        with pytest.raises((aiosqlite.IntegrityError, psycopg.errors.ForeignKeyViolation)):
            await repo.create_record(SECRET + "-invalid")
        assert trace.get_current_span() is parent
        assert await repo.read_record(record.id + 1) is None
    write, duplicate, rollback, _, failed, _ = check_spans(telemetry, system)
    assert write.parent == duplicate.parent == rollback.context
    assert rollback.attributes[OUTCOME] == "rolled_back"
    assert failed.attributes[OUTCOME] == "commit_failed"
    if system == "sqlite":
        assert failed.attributes["smithplates.db.transaction.rolled_back"]
    for span in (duplicate, rollback, failed):
        assert span.status.status_code == trace.StatusCode.ERROR


async def test_cancel_after_write(database, telemetry, monkeypatch):
    system, connect = database
    async with connect() as (repo, _, conn):
        parent = trace.get_current_span()
        cursor = aiosqlite.Cursor if system == "sqlite" else psycopg.AsyncCursor
        fetchone = cursor.fetchone

        async def cancel(cursor):
            await fetchone(cursor)
            raise asyncio.CancelledError(SECRET)

        with monkeypatch.context() as patch:
            patch.setattr(cursor, "fetchone", cancel)
            with pytest.raises(asyncio.CancelledError):
                await repo.create_record(SECRET)
        assert trace.get_current_span() is parent
        assert await repo.read_record(1) is None
    cancelled, _ = check_spans(telemetry, system)
    assert cancelled.attributes["smithplates.outcome"] == "cancelled"
    assert cancelled.attributes[OUTCOME] == "rolled_back"


async def test_sqlite_begin_and_rollback_failure(telemetry, monkeypatch):
    async with aiosqlite.connect(":memory:") as conn:
        repo = RecordRepositoryAiosqliteService(conn)
        parent = trace.get_current_span()
        await conn.execute("BEGIN")
        with pytest.raises(aiosqlite.OperationalError):
            await repo.read_record(1)
        assert conn.in_transaction
        await conn.rollback()

        async def fail():
            raise RuntimeError(SECRET)

        monkeypatch.setattr(conn, "rollback", fail)
        with pytest.raises(RuntimeError, match=SECRET):
            await repo.read_record(1)
        assert trace.get_current_span() is parent
    begin, rollback = check_spans(telemetry, "sqlite")
    assert begin.attributes[OUTCOME] == "begin_failed"
    assert rollback.attributes[OUTCOME] == "rollback_failed"


async def test_postgres_savepoint_and_suppressed_rollback(postgres_server, telemetry):
    async with await psycopg.AsyncConnection.connect(postgres_server) as conn:
        calls = 0

        async def abort():
            nonlocal calls
            calls += 1
            raise psycopg.Rollback()

        async with psycopg_transaction_run.transaction(conn):
            async with psycopg_transaction_run.transaction(conn):
                await psycopg_transaction_run.run(conn, None, abort)
            assert calls == 1
    inner, outer = check_spans(telemetry, "postgresql")
    assert inner.attributes[OUTCOME] == "savepoint"
    assert outer.attributes[OUTCOME] == "committed"


async def test_postgres_lost_connection_does_not_confirm_rollback(postgres_server, telemetry):
    parent = trace.get_current_span()
    async with await psycopg.AsyncConnection.connect(postgres_server) as conn:
        with pytest.raises(RuntimeError, match=SECRET):
            async with psycopg_transaction_run.transaction(conn):
                await conn.close()
                raise RuntimeError(SECRET)
    assert trace.get_current_span() is parent
    (group,) = check_spans(telemetry, "postgresql")
    assert group.attributes[OUTCOME] == "unknown"
    assert "smithplates.db.transaction.rolled_back" not in group.attributes
