# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

from generated.records.models.store_models import (
    Item,
    Saved,
)

T = TypeVar("T", contravariant=True)


class StoreServiceProtocol(Protocol[T]):
    async def save(
        self,
        label: str | None,
        *,
        transaction: T | None = None,
    ) -> Saved: ...
    async def get(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> Item | None: ...
