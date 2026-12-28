# Generated from example#FlagRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.example.flag_repository_protocol import FlagRepositoryServiceProtocol
from generated.example.models.flag_repository_models import (
    Flag,
)
from generated.example.postgres.psycopg_transaction_run import run
from psycopg.rows import class_row


class FlagRepositoryPsycopgService(FlagRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_flag(
        self,
        label: str | None,
        enabled: bool | None,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> uuid.UUID:
        async def execute() -> uuid.UUID:
            cur = await self._connection.execute(
                """INSERT INTO flags (label, enabled) VALUES (%s, %s) RETURNING id;""",
                (label, enabled),
            )
            row = await cur.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            return _read_uuid(row, 0)

        return await run(self._connection, transaction, execute)

    @override
    async def get_flag(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Flag | None:
        async def execute() -> Flag | None:
            async with self._connection.cursor(row_factory=class_row(Flag)) as cur:
                await cur.execute(
                    """SELECT flags.id, flags.label, flags.enabled
FROM flags
WHERE id = %s;""",
                    (_require_uuid(id),),
                )
                return await cur.fetchone()

        return await run(self._connection, transaction, execute)

    @override
    async def update_flag(
        self,
        label: str | None,
        enabled: bool | None,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> bool:
        async def execute() -> bool:
            cur = await self._connection.execute(
                """UPDATE flags
SET label = %s, enabled = %s
WHERE id = %s;""",
                (label, enabled, _require_uuid(id)),
            )
            return cur.rowcount > 0

        return await run(self._connection, transaction, execute)


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _read_uuid(row: tuple[object, ...], index: int) -> uuid.UUID:
    value = row[index]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
