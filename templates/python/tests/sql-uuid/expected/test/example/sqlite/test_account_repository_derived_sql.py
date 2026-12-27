# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from collections.abc import AsyncIterator
from pathlib import Path

import aiosqlite
import pytest
import pytest_asyncio
from generated.example.models.account_repository_models import (
    Account,
)
from generated.example.sqlite.account_repository_aiosqlite import AccountRepositoryAiosqliteService
from generated.example.sqlite.sqlite_migrations import SqliteMigrationService

MIGRATIONS_DIRECTORY = Path(__file__).resolve().parents[3] / "db" / "migrations" / "sqlite"


@pytest_asyncio.fixture
async def account_repository_service() -> AsyncIterator[AccountRepositoryAiosqliteService]:
    connection = await aiosqlite.connect(":memory:")
    migration_service = SqliteMigrationService(connection, migrations_directory=MIGRATIONS_DIRECTORY)
    await migration_service.migrate_all()
    await connection.commit()
    try:
        yield AccountRepositoryAiosqliteService(connection)
    finally:
        await connection.close()


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_lifecycle(account_repository_service: AccountRepositoryAiosqliteService) -> None:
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
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_commit(
    account_repository_service: AccountRepositoryAiosqliteService,
) -> None:
    connection = account_repository_service._connection
    await connection.execute("BEGIN")
    try:
        entity_id_result = await account_repository_service.create_account(
            parent=None,
            token=uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e"),
            contacts=[uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")],
            external_id=None,
            transaction=connection,
        )
        entity_id = entity_id_result.id
        assert isinstance(entity_id, uuid.UUID)

        fetched = await account_repository_service.get_account(id=entity_id, transaction=connection)
        assert isinstance(fetched, Account)
        assert fetched.parent is None
        assert fetched.token == uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e")
        assert fetched.contacts == [uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")]
        assert fetched.external_id is None
        await connection.commit()
    except BaseException:
        await connection.rollback()
        raise

    fetched_after_commit = await account_repository_service.get_account(id=entity_id)
    assert isinstance(fetched_after_commit, Account)
    assert fetched_after_commit.parent is None
    assert fetched_after_commit.token == uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e")
    assert fetched_after_commit.contacts == [uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")]
    assert fetched_after_commit.external_id is None


@pytest.mark.integration
@pytest.mark.sqlite
@pytest.mark.asyncio
async def test_derived_sql_methods_transaction_rollback(
    account_repository_service: AccountRepositoryAiosqliteService,
) -> None:
    connection = account_repository_service._connection
    await connection.execute("BEGIN")
    entity_id_result = await account_repository_service.create_account(
        parent=None,
        token=uuid.UUID("6acc5933-ffe0-34da-bbce-0dc54ce01c9e"),
        contacts=[uuid.UUID("a7d36f1f-3c45-3ca9-a091-0501b449c839")],
        external_id=None,
        transaction=connection,
    )
    entity_id = entity_id_result.id
    assert isinstance(entity_id, uuid.UUID)
    await connection.rollback()

    missing = await account_repository_service.get_account(id=entity_id)
    assert missing is None
