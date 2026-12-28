# Generated from example#BookmarkRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

# custom protocol override
import uuid
from typing import Protocol, TypeVar

T = TypeVar("T", contravariant=True)


class BookmarkRepositoryServiceProtocol(Protocol[T]):
    async def create_bookmark(
        self,
        title: str | None,
        *,
        transaction: T | None = None,
    ) -> uuid.UUID: ...
