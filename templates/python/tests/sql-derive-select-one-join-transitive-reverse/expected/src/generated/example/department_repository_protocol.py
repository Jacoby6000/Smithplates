# Generated from example#DepartmentRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from typing import Protocol, TypeVar

from generated.example.models.department_repository_models import (
    Category,
    Widget,
)


@dataclass
class GetDepartmentResult:
    id: uuid.UUID
    name: str | None
    categories: list[Category]
    widgets: list[Widget]


T = TypeVar("T", contravariant=True)


class DepartmentRepositoryServiceProtocol(Protocol[T]):
    async def get_department(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> GetDepartmentResult | None: ...
