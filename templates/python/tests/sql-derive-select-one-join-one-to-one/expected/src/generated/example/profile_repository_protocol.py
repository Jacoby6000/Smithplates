# Generated from example#ProfileRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from typing import Protocol, TypeVar

from generated.example.models.profile_repository_models import (
    Bar,
)


@dataclass
class GetProfileResult:
    id: uuid.UUID
    display_name: str | None
    bar_id: uuid.UUID
    bar: Bar


T = TypeVar("T", contravariant=True)


class ProfileRepositoryServiceProtocol(Protocol[T]):
    async def get_profile(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> GetProfileResult | None: ...
