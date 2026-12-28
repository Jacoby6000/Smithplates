# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from collections.abc import AsyncIterator
from pathlib import Path

import psycopg
import pytest
import pytest_asyncio
from generated.records.models.store_models import (
    Item,
)
from generated.records.postgres.psycopg_migrations import PsycopgMigrationService
from generated.records.postgres.store_psycopg import StorePsycopgService

MIGRATIONS_DIRECTORY = Path(__file__).resolve().parents[3] / "db" / "migrations" / "postgres"


@pytest_asyncio.fixture
async def store_service(
    postgres_dsn: str,
) -> AsyncIterator[StorePsycopgService]:
    connection = await psycopg.AsyncConnection.connect(postgres_dsn)
    migration_service = PsycopgMigrationService(connection, migrations_directory=MIGRATIONS_DIRECTORY)
    await migration_service.migrate_all()
    await connection.commit()
    try:
        yield StorePsycopgService(connection)
    finally:
        await connection.close()


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_lifecycle(store_service: StorePsycopgService) -> None:
    entity_id_result = await store_service.save(label=None)
    entity_id = entity_id_result.id
    assert isinstance(entity_id, uuid.UUID)

    fetched = await store_service.get(id=entity_id)
    assert isinstance(fetched, Item)
    assert fetched.id == entity_id
    assert fetched.label is None


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_commit(store_service: StorePsycopgService) -> None:
    connection = store_service._connection
    async with connection.transaction() as tx:
        entity_id_result = await store_service.save(label=None, transaction=tx)
        entity_id = entity_id_result.id
        assert isinstance(entity_id, uuid.UUID)

        fetched = await store_service.get(id=entity_id, transaction=tx)
        assert isinstance(fetched, Item)
        assert fetched.label is None

    fetched_after_commit = await store_service.get(id=entity_id)
    assert isinstance(fetched_after_commit, Item)
    assert fetched_after_commit.label is None


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_rollback(store_service: StorePsycopgService) -> None:
    connection = store_service._connection
    entity_id: uuid.UUID | None = None
    with pytest.raises(RuntimeError, match="rollback probe"):
        async with connection.transaction() as tx:
            entity_id_result = await store_service.save(label=None, transaction=tx)
            entity_id = entity_id_result.id
            raise RuntimeError("rollback probe")

    assert entity_id is not None
    missing = await store_service.get(id=entity_id)
    assert missing is None
