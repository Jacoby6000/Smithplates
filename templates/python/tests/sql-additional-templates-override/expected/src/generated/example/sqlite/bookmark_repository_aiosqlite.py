# Generated from example#BookmarkRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import sqlite3
import uuid
from typing import cast, override

import aiosqlite
from generated.example.bookmark_repository_protocol import BookmarkRepositoryServiceProtocol
from generated.example.sqlite.sqlite_transaction_run import run


class BookmarkRepositoryAiosqliteService(BookmarkRepositoryServiceProtocol[aiosqlite.Connection]):
    def __init__(self, connection: aiosqlite.Connection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_bookmark(
        self,
        title: str | None,
        *,
        transaction: aiosqlite.Connection | None = None,
    ) -> uuid.UUID:
        async def execute(conn: aiosqlite.Connection) -> uuid.UUID:
            cursor = await conn.execute(
                """INSERT INTO bookmarks (title) VALUES (?) RETURNING id;""",
                (title,),
            )
            row = await cursor.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            return _read_uuid(row, 0)

        return await run(self._connection, transaction, execute)


def _read_uuid(row: tuple[object, ...] | sqlite3.Row, index: int) -> uuid.UUID:
    value = row[index]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
