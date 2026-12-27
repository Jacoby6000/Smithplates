# Generated from petstore.db#CategoryRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from typing import Protocol, TypeVar

from generated.petstore.db.models.category_repository_models import (
    CreateCategoryRecordOutput,
    Store,
)


@dataclass
class GetCategoryRecordResult:
    id: uuid.UUID
    name: str
    store_id: uuid.UUID
    store: Store


T = TypeVar("T", contravariant=True)


class CategoryRepositoryServiceProtocol(Protocol[T]):
    async def create_category_record(
        self,
        name: str,
        store_id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> CreateCategoryRecordOutput: ...
    async def get_category_record(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> GetCategoryRecordResult | None: ...
