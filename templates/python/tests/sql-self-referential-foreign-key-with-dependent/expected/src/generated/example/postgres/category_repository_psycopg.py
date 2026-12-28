# Generated from example#CategoryRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.example.category_repository_protocol import CategoryRepositoryServiceProtocol
from generated.example.models.category_repository_models import (
    Category,
)
from generated.example.postgres.psycopg_transaction_run import run
from psycopg.rows import class_row


class CategoryRepositoryPsycopgService(CategoryRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_category(
        self,
        name: str | None,
        parent_category_id: uuid.UUID | None,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> uuid.UUID:
        async def execute() -> uuid.UUID:
            cur = await self._connection.execute(
                """INSERT INTO categories (name, parent_category_id) VALUES (%s, %s) RETURNING id;""",
                (name, None if parent_category_id is None else _require_uuid(parent_category_id)),
            )
            row = await cur.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            return _read_uuid(row, 0)

        return await run(self._connection, transaction, execute)

    @override
    async def get_category(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> Category | None:
        async def execute() -> Category | None:
            async with self._connection.cursor(row_factory=class_row(Category)) as cur:
                await cur.execute(
                    """SELECT categories.id, categories.name, categories.parent_category_id
FROM categories
WHERE id = %s;""",
                    (_require_uuid(id),),
                )
                return await cur.fetchone()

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
