# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import sqlite3
from typing import cast, override

import aiosqlite
from generated.records.models.store_models import (
    Item,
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
    ) -> str:
        async def execute(conn: aiosqlite.Connection) -> str:
            cursor = await conn.execute(
                """INSERT INTO items (label) VALUES (?) RETURNING id;""",
                (label,),
            )
            row = await cursor.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            return _read_str(row, 0)

        return await run(self._connection, transaction, execute)

    @override
    async def get(
        self,
        id: str,
        *,
        transaction: aiosqlite.Connection | None = None,
    ) -> Item | None:
        async def execute(conn: aiosqlite.Connection) -> Item | None:
            cursor = await conn.execute(
                """SELECT items.id, items.label
FROM items
WHERE id = ?;""",
                (id,),
            )
            row = await cursor.fetchone()
            if row is None:
                return None
            return _Item_row_factory(cursor, row)

        return await run(self._connection, transaction, execute)


def _Item_row_factory(cursor: object, row: tuple[object, ...] | sqlite3.Row) -> Item:
    return Item(
        id=_read_str(row, 0),
        label=None if row[1] is None else _read_str(row, 1),
    )


def _read_str(row: tuple[object, ...] | sqlite3.Row, index: int) -> str:
    return cast(str, row[index])
