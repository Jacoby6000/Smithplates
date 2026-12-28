# Generated from example#RecordRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

from generated.example.models.record_repository_models import (
    Branch,
    Choice,
    Leaf,
    Record,
    SingletonChoice,
)

T = TypeVar("T", contravariant=True)


class RecordRepositoryServiceProtocol(Protocol[T]):
    async def create_record(
        self,
        leaves: dict[str, Leaf],
        choices: list[Choice],
        singleton_choices: list[SingletonChoice],
        groups: dict[str, list[Branch]] | None,
        *,
        transaction: T | None = None,
    ) -> uuid.UUID: ...
    async def get_record(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> Record | None: ...
    async def update_record(
        self,
        leaves: dict[str, Leaf],
        choices: list[Choice],
        singleton_choices: list[SingletonChoice],
        groups: dict[str, list[Branch]] | None,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
    async def delete_record(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
