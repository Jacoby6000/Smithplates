# Generated from example#BookmarkRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

T = TypeVar("T", contravariant=True)


class BookmarkRepositoryServiceProtocol(Protocol[T]):
    async def update_bookmark(
        self,
        title: str | None,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
