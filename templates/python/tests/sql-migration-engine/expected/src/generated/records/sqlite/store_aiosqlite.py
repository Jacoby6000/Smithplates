# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import sqlite3
import uuid
from typing import cast, override

import aiosqlite
from generated.records.models.store_models import (
    Item,
    Saved,
)
from generated.records.sqlite.sqlite_transaction_run import run
from generated.records.store_protocol import StoreServiceProtocol


class StoreAiosqliteService(StoreServiceProtocol[aiosqlite.Connection]):
    def __init__(self, connection: aiosqlite.Connection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def save(
        self,
        label: str | None,
        *,
        transaction: aiosqlite.Connection | None = None,
    ) -> Saved:
        async def execute(conn: aiosqlite.Connection) -> Saved:
            cursor = await conn.execute(
                """INSERT INTO items (label) VALUES (?) RETURNING id;""",
                (label,),
            )
            row = await cursor.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            named_row = _as_sqlite_named_row(cursor, row)
            return Saved(
                id=_read_uuid_col(named_row, "id"),
            )

        return await run(self._connection, transaction, execute)

    @override
    async def get(
        self,
        id: uuid.UUID,
        *,
        transaction: aiosqlite.Connection | None = None,
    ) -> Item | None:
        async def execute(conn: aiosqlite.Connection) -> Item | None:
            cursor = await conn.execute(
                """SELECT items.id, items.label
FROM items
WHERE id = ?;""",
                (_bind_uuid(id),),
            )
            row = await cursor.fetchone()
            if row is None:
                return None
            return _Item_row_factory(cursor, row)

        return await run(self._connection, transaction, execute)


def _Item_row_factory(cursor: object, row: tuple[object, ...] | sqlite3.Row) -> Item:
    return Item(
        id=_read_uuid(row, 0),
        label=None if row[1] is None else _read_str(row, 1),
    )


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _bind_uuid(value: object) -> str:
    return str(_require_uuid(value))


def _as_sqlite_named_row(
    cursor: sqlite3.Cursor | aiosqlite.Cursor,
    row: tuple[object, ...] | sqlite3.Row,
) -> dict[str, object]:
    if type(row) is not tuple:
        named = cast(sqlite3.Row, row)
        return {key: cast(object, named[key]) for key in named}
    description = cast(tuple[tuple[object, ...], ...], cursor.description)
    return {cast(str, column[0]): row[index] for index, column in enumerate(description)}


def _read_str(row: tuple[object, ...] | sqlite3.Row, index: int) -> str:
    return cast(str, row[index])


def _read_uuid(row: tuple[object, ...] | sqlite3.Row, index: int) -> uuid.UUID:
    value = row[index]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))


def _read_uuid_col(row: dict[str, object], column: str) -> uuid.UUID:
    value = row[column]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
