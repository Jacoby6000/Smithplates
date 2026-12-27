# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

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
        id: str,
        *,
        transaction: T | None = None,
    ) -> Item | None: ...
