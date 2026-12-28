# Generated from petstore.db#CategoryRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from psycopg.rows import dict_row

from generated.petstore.db.category_repository_protocol import (
    CategoryRepositoryServiceProtocol,
    GetCategoryRecordResult,
)
from generated.petstore.db.models.category_repository_models import (
    CreateCategoryRecordOutput,
    Store,
)
from generated.petstore.db.postgres.psycopg_transaction_run import run


class CategoryRepositoryPsycopgService(CategoryRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_category_record(
        self,
        name: str,
        store_id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> CreateCategoryRecordOutput:
        async def execute() -> CreateCategoryRecordOutput:
            async with self._connection.cursor(row_factory=dict_row) as cur:
                await cur.execute(
                    """INSERT INTO categories (name, store_id) VALUES (%s, %s) RETURNING id;""",
                    (name, _require_uuid(store_id)),
                )
                row = await cur.fetchone()
                if row is None:
                    raise RuntimeError("INSERT RETURNING produced no row")
                return CreateCategoryRecordOutput(
                    id=_read_uuid_col(row, "id"),
                )

        return await run(self._connection, transaction, execute)

    @override
    async def get_category_record(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> GetCategoryRecordResult | None:
        async def execute() -> GetCategoryRecordResult | None:
            cur = await self._connection.execute(
                """SELECT categories.id, categories.name, categories.store_id, s.id AS s_id, s.name AS s_name
FROM categories AS categories
INNER JOIN stores AS s ON categories.store_id = s.id
WHERE categories.id = %s;""",
                (_require_uuid(id),),
            )
            row = await cur.fetchone()
            if row is None:
                return None
            return GetCategoryRecordResult(
                id=_read_uuid(row, 0),
                name=_read_str(row, 1),
                store_id=_read_uuid(row, 2),
                store=Store(
                    id=_read_uuid(row, 3),
                    name=_read_str(row, 4),
                ),
            )

        return await run(self._connection, transaction, execute)


def _require_uuid(value: object) -> uuid.UUID:
    if not isinstance(value, uuid.UUID):
        raise TypeError("expected uuid.UUID")
    return value


def _read_str(row: tuple[object, ...], index: int) -> str:
    return cast(str, row[index])


def _read_uuid(row: tuple[object, ...], index: int) -> uuid.UUID:
    value = row[index]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))


def _read_uuid_col(row: dict[str, object], column: str) -> uuid.UUID:
    value = row[column]
    if isinstance(value, uuid.UUID):
        return value
    return uuid.UUID(cast(str, value))
