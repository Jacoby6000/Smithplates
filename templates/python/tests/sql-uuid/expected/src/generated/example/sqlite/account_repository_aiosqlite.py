# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import json
import sqlite3
import uuid
from typing import cast, override

import aiosqlite
from generated.example.account_repository_protocol import AccountRepositoryServiceProtocol
from generated.example.models.account_repository_models import (
    Account,
    AccountId,
    ContactId,
    Created,
    Updated,
)
from generated.example.sqlite.sqlite_transaction_run import run


class AccountRepositoryAiosqliteService(AccountRepositoryServiceProtocol[aiosqlite.Connection]):
    def __init__(self, connection: aiosqlite.Connection) -> None:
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
        transaction: aiosqlite.Connection | None = None,
    ) -> Created:
        async def execute(conn: aiosqlite.Connection) -> Created:
            cursor = await conn.execute(
                """INSERT INTO accounts (parent, token, contacts, external_id) VALUES (?, ?, ?, ?) RETURNING pk;""",
                (
                    None if parent is None else _bind_uuid(parent),
                    _bind_uuid(token),
                    _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(contacts),
                    external_id,
                ),
            )
            row = await cursor.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            named_row = _as_sqlite_named_row(cursor, row)
            return Created(
                id=_read_uuid_col(named_row, "pk"),
            )

        return await run(self._connection, transaction, execute)

    @override
    async def get_account(
        self,
        id: AccountId,
        *,
        transaction: aiosqlite.Connection | None = None,
    ) -> Account | None:
        async def execute(conn: aiosqlite.Connection) -> Account | None:
            cursor = await conn.execute(
                """SELECT accounts.pk, accounts.parent, accounts.token, accounts.contacts, accounts.external_id
FROM accounts
WHERE pk = ?;""",
                (_bind_uuid(id),),
            )
            row = await cursor.fetchone()
            if row is None:
                return None
            named_row = _as_sqlite_named_row(cursor, row)
            return Account(
                id=_read_uuid_col(named_row, "pk"),
                parent=None if named_row["parent"] is None else _read_uuid_col(named_row, "parent"),
                token=_read_uuid_col(named_row, "token"),
                contacts=_read_collection_4c6973745b557569645b436f6e7461637449645d5d_col(named_row, "contacts"),
                external_id=None if named_row["external_id"] is None else _read_str_col(named_row, "external_id"),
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
        transaction: aiosqlite.Connection | None = None,
    ) -> Updated:
        async def execute(conn: aiosqlite.Connection) -> Updated:
            cursor = await conn.execute(
                """UPDATE accounts
SET parent = ?, token = ?, contacts = ?, external_id = ?
WHERE pk = ?;""",
                (
                    None if parent is None else _bind_uuid(parent),
                    _bind_uuid(token),
                    _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(contacts),
                    external_id,
                    _bind_uuid(id),
                ),
            )
            return Updated(
                updated=cursor.rowcount > 0,
            )

        return await run(self._connection, transaction, execute)


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _bind_uuid(value: object) -> str:
    return str(_require_uuid(value))


def _json_bind_collection_4c6973745b557569645b436f6e7461637449645d5d(value: list[ContactId] | None) -> str | None:
    if value is None:
        return None
    return json.dumps([str(_require_uuid(item)) for item in value])


def _read_collection_4c6973745b557569645b436f6e7461637449645d5d(
    row: tuple[object, ...] | sqlite3.Row, index: int
) -> list[ContactId]:
    data = json.loads(cast(str, row[index]))
    return [uuid.UUID(cast(str, item)) for item in cast(list[object], data)]


def _read_collection_4c6973745b557569645b436f6e7461637449645d5d_col(
    row: dict[str, object], column: str
) -> list[ContactId]:
    data = json.loads(cast(str, row[column]))
    return [uuid.UUID(cast(str, item)) for item in cast(list[object], data)]


def _as_sqlite_named_row(
    cursor: sqlite3.Cursor | aiosqlite.Cursor,
    row: tuple[object, ...] | sqlite3.Row,
) -> dict[str, object]:
    if type(row) is not tuple:
        named = cast(sqlite3.Row, row)
        return {key: cast(object, named[key]) for key in named}
    description = cast(tuple[tuple[object, ...], ...], cursor.description)
    return {cast(str, column[0]): row[index] for index, column in enumerate(description)}


def _read_str_col(row: dict[str, object], column: str) -> str:
    return cast(str, row[column])


def _read_uuid_col(row: dict[str, object], column: str) -> uuid.UUID:
    value = row[column]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
