# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.records.models.store_models import (
    Item,
    Saved,
)
from generated.records.postgres.psycopg_transaction_run import run
from generated.records.store_protocol import StoreServiceProtocol
from psycopg.rows import class_row, dict_row


class StorePsycopgService(StoreServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def save(
        self,
        label: str | None,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Saved:
        async def execute() -> Saved:
            async with self._connection.cursor(row_factory=dict_row) as cur:
                await cur.execute(
                    """INSERT INTO items (label) VALUES (%s) RETURNING id;""",
                    (label,),
                )
                row = await cur.fetchone()
                if row is None:
                    raise RuntimeError("INSERT RETURNING produced no row")
                return Saved(
                    id=_read_uuid_col(row, "id"),
                )

        return await run(self._connection, transaction, execute)

    @override
    async def get(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Item | None:
        async def execute() -> Item | None:
            async with self._connection.cursor(row_factory=class_row(Item)) as cur:
                await cur.execute(
                    """SELECT items.id, items.label
FROM items
WHERE id = %s;""",
                    (_require_uuid(id),),
                )
                return await cur.fetchone()

        return await run(self._connection, transaction, execute)


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _read_uuid_col(row: dict[str, object], column: str) -> uuid.UUID:
    value = row[column]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
