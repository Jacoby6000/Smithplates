# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.example.account_repository_protocol import AccountRepositoryServiceProtocol
from generated.example.models.account_repository_models import (
    Account,
    AccountId,
    ContactId,
    Created,
    Updated,
)
from generated.example.postgres.psycopg_transaction_run import run
from psycopg.rows import dict_row
from psycopg.types.json import Jsonb


class AccountRepositoryPsycopgService(AccountRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_account(
        self,
        parent: uuid.UUID | None,
        token: uuid.UUID,
        contacts: list[ContactId],
        external_id: str | None,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Created:
        async def execute() -> Created:
            async with self._connection.cursor(row_factory=dict_row) as cur:
                await cur.execute(
                    """INSERT INTO accounts (parent, token, contacts, external_id) VALUES (%s, %s, %s, %s) RETURNING pk;""",
                    (
                        None if parent is None else _require_uuid(parent),
                        _require_uuid(token),
                        _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(contacts),
                        external_id,
                    ),
                )
                row = await cur.fetchone()
                if row is None:
                    raise RuntimeError("INSERT RETURNING produced no row")
                return Created(
                    id=_read_uuid_col(row, "pk"),
                )

        return await run(self._connection, transaction, execute)

    @override
    async def get_account(
        self,
        id: AccountId,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Account | None:
        async def execute() -> Account | None:
            async with self._connection.cursor(row_factory=dict_row) as cur:
                await cur.execute(
                    """SELECT accounts.pk, accounts.parent, accounts.token, accounts.contacts, accounts.external_id
FROM accounts
WHERE pk = %s;""",
                    (_require_uuid(id),),
                )
                row = await cur.fetchone()
                if row is None:
                    return None
                return Account(
                    id=_read_uuid_col(row, "pk"),
                    parent=None if row["parent"] is None else _read_uuid_col(row, "parent"),
                    token=_read_uuid_col(row, "token"),
                    contacts=_read_collection_4c6973745b557569645b436f6e7461637449645d5d_col(row, "contacts"),
                    external_id=None if row["external_id"] is None else _read_str_col(row, "external_id"),
                )

        return await run(self._connection, transaction, execute)

    @override
    async def update_account(
        self,
        parent: uuid.UUID | None,
        token: uuid.UUID,
        contacts: list[ContactId],
        external_id: str | None,
        id: AccountId,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Updated:
        async def execute() -> Updated:
            cur = await self._connection.execute(
                """UPDATE accounts
SET parent = %s, token = %s, contacts = %s, external_id = %s
WHERE pk = %s;""",
                (
                    None if parent is None else _require_uuid(parent),
                    _require_uuid(token),
                    _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(contacts),
                    external_id,
                    _require_uuid(id),
                ),
            )
            return Updated(
                updated=cur.rowcount > 0,
            )

        return await run(self._connection, transaction, execute)


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(value: list[ContactId] | None) -> Jsonb | None:
    if value is None:
        return None
    return Jsonb([str(_require_uuid(item)) for item in value])


def _read_collection_4c6973745b557569645b436f6e7461637449645d5d(row: tuple[object, ...], index: int) -> list[ContactId]:
    data = row[index]
    return [uuid.UUID(cast(str, item)) for item in cast(list[object], data)]


def _read_collection_4c6973745b557569645b436f6e7461637449645d5d_col(
    row: dict[str, object], column: str
) -> list[ContactId]:
    data = row[column]
    return [uuid.UUID(cast(str, item)) for item in cast(list[object], data)]


def _read_str_col(row: dict[str, object], column: str) -> str:
    return cast(str, row[column])


def _read_uuid_col(row: dict[str, object], column: str) -> uuid.UUID:
    value = row[column]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
