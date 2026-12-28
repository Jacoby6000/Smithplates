# Generated from example#OrderRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from collections.abc import AsyncIterator
from pathlib import Path

import psycopg
import pytest
import pytest_asyncio
from generated.example.order_repository_protocol import (
    GetOrderResult,
)
from generated.example.postgres.order_repository_psycopg import OrderRepositoryPsycopgService
from generated.example.postgres.psycopg_migrations import PsycopgMigrationService

MIGRATIONS_DIRECTORY = Path(__file__).resolve().parents[3] / "db" / "migrations" / "postgres"


@pytest_asyncio.fixture
async def order_repository_service(
    postgres_dsn: str,
) -> AsyncIterator[OrderRepositoryPsycopgService]:
    connection = await psycopg.AsyncConnection.connect(postgres_dsn)
    migration_service = PsycopgMigrationService(connection, migrations_directory=MIGRATIONS_DIRECTORY)
    await migration_service.migrate_all()
    await connection.commit()
    try:
        yield OrderRepositoryPsycopgService(connection)
    finally:
        await connection.close()


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_lifecycle(order_repository_service: OrderRepositoryPsycopgService) -> None:
    entity_id_result = await order_repository_service.create_order(label="integration-label")
    entity_id = entity_id_result
    assert isinstance(entity_id, uuid.UUID)

    fetched = await order_repository_service.get_order(id=entity_id)
    assert isinstance(fetched, GetOrderResult)
    assert fetched.id == entity_id
    assert fetched.label == "integration-label"


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_commit(order_repository_service: OrderRepositoryPsycopgService) -> None:
    connection = order_repository_service._connection
    async with connection.transaction() as tx:
        entity_id_result = await order_repository_service.create_order(label="integration-label", transaction=tx)
        entity_id = entity_id_result
        assert isinstance(entity_id, uuid.UUID)

        fetched = await order_repository_service.get_order(id=entity_id, transaction=tx)
        assert isinstance(fetched, GetOrderResult)
        assert fetched.label == "integration-label"

    fetched_after_commit = await order_repository_service.get_order(id=entity_id)
    assert isinstance(fetched_after_commit, GetOrderResult)
    assert fetched_after_commit.label == "integration-label"


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_rollback(
    order_repository_service: OrderRepositoryPsycopgService,
) -> None:
    connection = order_repository_service._connection
    entity_id: uuid.UUID | None = None
    with pytest.raises(RuntimeError, match="rollback probe"):
        async with connection.transaction() as tx:
            entity_id_result = await order_repository_service.create_order(label="integration-label", transaction=tx)
            entity_id = entity_id_result
            raise RuntimeError("rollback probe")

    assert entity_id is not None
    missing = await order_repository_service.get_order(id=entity_id)
    assert missing is None
