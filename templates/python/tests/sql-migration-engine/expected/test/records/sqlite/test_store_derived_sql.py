# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

from collections.abc import AsyncIterator
from pathlib import Path

import aiosqlite
import pytest
import pytest_asyncio
from generated.records.models.store_models import (
    Item,
)
from generated.records.sqlite.sqlite_migrations import SqliteMigrationService
from generated.records.sqlite.store_aiosqlite import StoreAiosqliteService

MIGRATIONS_DIRECTORY = Path(__file__).resolve().parents[3] / "db" / "migrations" / "sqlite"


@pytest_asyncio.fixture
async def store_service() -> AsyncIterator[StoreAiosqliteService]:
    connection = await aiosqlite.connect(":memory:")
    migration_service = SqliteMigrationService(connection, migrations_directory=MIGRATIONS_DIRECTORY)
    await migration_service.migrate_all()
    await connection.commit()
    try:
        yield StoreAiosqliteService(connection)
    finally:
        await connection.close()


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_lifecycle(store_service: StoreAiosqliteService) -> None:
    entity_id_result = await store_service.save(label=None)
    entity_id = entity_id_result.id
    assert isinstance(entity_id, str)
    assert entity_id

    fetched = await store_service.get(id=entity_id)
    assert isinstance(fetched, Item)
    assert fetched.label is None


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_commit(store_service: StoreAiosqliteService) -> None:
    connection = store_service._connection
    await connection.execute("BEGIN")
    try:
        entity_id_result = await store_service.save(label=None, transaction=connection)
        entity_id = entity_id_result.id
        assert isinstance(entity_id, str)
        assert entity_id

        fetched = await store_service.get(id=entity_id, transaction=connection)
        assert isinstance(fetched, Item)
        assert fetched.label is None
        await connection.commit()
    except BaseException:
        await connection.rollback()
        raise

    fetched_after_commit = await store_service.get(id=entity_id)
    assert isinstance(fetched_after_commit, Item)
    assert fetched_after_commit.label is None


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_rollback(store_service: StoreAiosqliteService) -> None:
    connection = store_service._connection
    await connection.execute("BEGIN")
    entity_id_result = await store_service.save(label=None, transaction=connection)
    entity_id = entity_id_result.id
    assert isinstance(entity_id, str)
    assert entity_id
    await connection.rollback()

    missing = await store_service.get(id=entity_id)
    assert missing is None
