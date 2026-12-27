# Generated from example#WidgetRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.example.models.widget_repository_models import (
    Category,
)
from generated.example.postgres.psycopg_transaction_run import run
from generated.example.widget_repository_protocol import (
    GetWidgetResult,
    WidgetRepositoryServiceProtocol,
)


class WidgetRepositoryPsycopgService(WidgetRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def get_widget(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> GetWidgetResult | None:
        async def execute() -> GetWidgetResult | None:
            cur = await self._connection.execute(
                """SELECT widgets.id, widgets.title, widgets.category_id, c.id AS c_id, c.name AS c_name
FROM widgets AS widgets
LEFT JOIN categories AS c ON widgets.category_id = c.id
WHERE widgets.id = %s;""",
                (_require_uuid(id),),
            )
            row = await cur.fetchone()
            if row is None:
                return None
            return GetWidgetResult(
                id=_read_uuid(row, 0),
                title=None if row[1] is None else _read_str(row, 1),
                category_id=None if row[2] is None else _read_uuid(row, 2),
                category=None
                if row[3] is None
                else Category(
                    id=_read_uuid(row, 3),
                    name=None if row[4] is None else _read_str(row, 4),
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
