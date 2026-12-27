# Generated from example#TreeNodeRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import cast, override

import psycopg
from generated.example.models.tree_node_repository_models import (
    TreeNode,
)
from generated.example.postgres.psycopg_transaction_run import run
from generated.example.tree_node_repository_protocol import TreeNodeRepositoryServiceProtocol
from psycopg.rows import class_row


class TreeNodeRepositoryPsycopgService(TreeNodeRepositoryServiceProtocol[psycopg.AsyncTransaction]):
    def __init__(self, connection: psycopg.AsyncConnection) -> None:
        super().__init__()
        self._connection = connection

    @override
    async def create_tree_node(
        self,
        label: str | None,
        parent_node_id: uuid.UUID | None,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> uuid.UUID:
        async def execute() -> uuid.UUID:
            cur = await self._connection.execute(
                """INSERT INTO tree_nodes (label, parent_node_id) VALUES (%s, %s) RETURNING id;""",
                (label, None if parent_node_id is None else _require_uuid(parent_node_id)),
            )
            row = await cur.fetchone()
            if row is None:
                raise RuntimeError("INSERT RETURNING produced no row")
            return _read_uuid(row, 0)

        return await run(self._connection, transaction, execute)

    @override
    async def get_tree_node(
        self,
        id: uuid.UUID,
        *,
        transaction: psycopg.AsyncTransaction | None = None,
    ) -> TreeNode | None:
        async def execute() -> TreeNode | None:
            async with self._connection.cursor(row_factory=class_row(TreeNode)) as cur:
                await cur.execute(
                    """SELECT tree_nodes.id, tree_nodes.label, tree_nodes.parent_node_id
FROM tree_nodes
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
