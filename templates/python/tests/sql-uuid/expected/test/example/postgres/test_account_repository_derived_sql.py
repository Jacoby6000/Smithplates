# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from collections.abc import AsyncIterator
from pathlib import Path

import psycopg
import pytest
import pytest_asyncio
from generated.example.models.account_repository_models import (
    Account,
)
from generated.example.postgres.account_repository_psycopg import AccountRepositoryPsycopgService
from generated.example.postgres.psycopg_migrations import PsycopgMigrationService

MIGRATIONS_DIRECTORY = Path(__file__).resolve().parents[3] / "db" / "migrations" / "postgres"


@pytest_asyncio.fixture
async def account_repository_service(
    postgres_dsn: str,
) -> AsyncIterator[AccountRepositoryPsycopgService]:
    connection = await psycopg.AsyncConnection.connect(postgres_dsn)
    migration_service = PsycopgMigrationService(connection, migrations_directory=MIGRATIONS_DIRECTORY)
    await migration_service.migrate_all()
    await connection.execute("""DELETE FROM accounts WHERE token = '6acc5933-ffe0-34da-bbce-0dc54ce01c9e';""")
    await connection.commit()
    try:
        yield AccountRepositoryPsycopgService(connection)
    finally:
        await connection.close()


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_lifecycle(account_repository_service: AccountRepositoryPsycopgService) -> None:
    entity_id_result = await account_repository_service.create_account(
        parent=None,
        token=uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e"),
        contacts=[uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")],
        external_id=None,
    )
    entity_id = entity_id_result.id
    assert isinstance(entity_id, uuid.UUID)

    fetched = await account_repository_service.get_account(id=entity_id)
    assert isinstance(fetched, Account)
    assert fetched.id == entity_id
    assert fetched.parent is None
    assert fetched.token == uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e")
    assert fetched.contacts == [uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")]
    assert fetched.external_id is None

    updated = await account_repository_service.update_account(
        parent=None,
        token=uuid.UUID("028bef02-2235-31b3-ad7a-960bd14ff491"),
        contacts=[uuid.UUID("544e6775-a61b-3d84-a4da-60887aad5177")],
        external_id=None,
        id=entity_id,
    )
    assert updated.updated is True

    fetched_after_update = await account_repository_service.get_account(id=entity_id)
    assert isinstance(fetched_after_update, Account)
    assert fetched_after_update.parent is None
    assert fetched_after_update.token == uuid.UUID("028bef02-2235-31b3-ad7a-960bd14ff491")
    assert fetched_after_update.contacts == [uuid.UUID("544e6775-a61b-3d84-a4da-60887aad5177")]
    assert fetched_after_update.external_id is None


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_commit(
    account_repository_service: AccountRepositoryPsycopgService,
) -> None:
    connection = account_repository_service._connection
    async with connection.transaction() as tx:
        entity_id_result = await account_repository_service.create_account(
            parent=None,
            token=uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e"),
            contacts=[uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")],
            external_id=None,
            transaction=tx,
        )
        entity_id = entity_id_result.id
        assert isinstance(entity_id, uuid.UUID)

        fetched = await account_repository_service.get_account(id=entity_id, transaction=tx)
        assert isinstance(fetched, Account)
        assert fetched.parent is None
        assert fetched.token == uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e")
        assert fetched.contacts == [uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")]
        assert fetched.external_id is None

    fetched_after_commit = await account_repository_service.get_account(id=entity_id)
    assert isinstance(fetched_after_commit, Account)
    assert fetched_after_commit.parent is None
    assert fetched_after_commit.token == uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e")
    assert fetched_after_commit.contacts == [uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")]
    assert fetched_after_commit.external_id is None


@pytest.mark.integration
@pytest.mark.postgres
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_rollback(
    account_repository_service: AccountRepositoryPsycopgService,
) -> None:
    connection = account_repository_service._connection
    entity_id: uuid.UUID | None = None
    with pytest.raises(RuntimeError, match="rollback probe"):
        async with connection.transaction() as tx:
            entity_id_result = await account_repository_service.create_account(
                parent=None,
                token=uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e"),
                contacts=[uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")],
                external_id=None,
                transaction=tx,
            )
            entity_id = entity_id_result.id
            raise RuntimeError("rollback probe")

    assert entity_id is not None
    missing = await account_repository_service.get_account(id=entity_id)
    assert missing is None
