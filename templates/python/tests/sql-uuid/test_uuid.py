"""Exercise the generated UUID boundary against both drivers."""

from pathlib import Path
from typing import Protocol, cast, get_type_hints
from uuid import UUID, uuid4

import aiosqlite
import psycopg
import pytest
from generated.example.account_repository_protocol import AccountRepositoryServiceProtocol
from generated.example.models.account_repository_models import Account, AccountId, ContactId, Created
from generated.example.postgres.account_repository_psycopg import AccountRepositoryPsycopgService
from generated.example.sqlite.account_repository_aiosqlite import AccountRepositoryAiosqliteService

MIGRATIONS = Path(__file__).parent / "expected/db/migrations"


class PostgresContainer(Protocol):
    def get_connection_url(self) -> str: ...


async def exercise(service: AccountRepositoryPsycopgService | AccountRepositoryAiosqliteService) -> Account:
    assert AccountId is UUID
    assert ContactId is UUID
    assert get_type_hints(Account)["id"] is UUID
    assert get_type_hints(Created)["id"] is UUID
    for method in (AccountRepositoryServiceProtocol.create_account, service.create_account):
        hints = get_type_hints(method)
        assert hints["parent"] == UUID | None
        assert hints["token"] is UUID
        assert hints["contacts"] == list[UUID]
        assert hints["external_id"] == str | None

    parent = await service.create_account(None, uuid4(), [], None)
    assert isinstance(parent.id, UUID)
    token, contact = uuid4(), uuid4()
    child = await service.create_account(parent.id, token, [contact], "plain")
    row = await service.get_account(child.id)
    assert row is not None
    assert row == Account(child.id, parent.id, token, [contact], "plain")
    with pytest.raises(TypeError, match=r"uuid\.UUID"):
        await service.create_account(None, cast(UUID, "invalid"), [], None)
    with pytest.raises(TypeError, match=r"uuid\.UUID"):
        await service.get_account(cast(UUID, str(child.id)))
    return row


@pytest.mark.integration
@pytest.mark.sqlite
async def test_sqlite_uuid_text() -> None:
    async with aiosqlite.connect(":memory:") as connection:
        await connection.executescript((MIGRATIONS / "sqlite/v1_initial_schema.sql").read_text())
        service = AccountRepositoryAiosqliteService(connection)
        row = await exercise(service)
        cursor = await connection.execute("SELECT token FROM accounts WHERE pk = ?", (str(row.id),))
        assert await cursor.fetchone() == (str(row.token),)
        await connection.execute("UPDATE accounts SET token = 'invalid' WHERE pk = ?", (str(row.id),))
        await connection.commit()
        with pytest.raises(ValueError):
            await service.get_account(row.id)


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_native_uuid(postgres_container: PostgresContainer) -> None:
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url()) as connection:
        await connection.execute((MIGRATIONS / "postgres/v1_initial_schema.sql").read_text())
        await connection.commit()
        row = await exercise(AccountRepositoryPsycopgService(connection))
        cursor = await connection.execute("SELECT token FROM accounts WHERE pk = %s", (row.id,))
        assert await cursor.fetchone() == (row.token,)
