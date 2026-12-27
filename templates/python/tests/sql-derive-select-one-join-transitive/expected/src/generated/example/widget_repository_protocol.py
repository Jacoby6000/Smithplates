# Generated from example#WidgetRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from typing import Protocol, TypeVar

from generated.example.models.widget_repository_models import (
    Category,
    Department,
)


@dataclass
class GetWidgetResult:
    id: uuid.UUID
    title: str | None
    category_id: uuid.UUID
    category: Category
    department: Department


T = TypeVar("T", contravariant=True)


class WidgetRepositoryServiceProtocol(Protocol[T]):
    async def get_widget(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> GetWidgetResult | None: ...
