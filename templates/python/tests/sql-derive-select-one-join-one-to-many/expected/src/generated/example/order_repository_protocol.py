# Generated from example#OrderRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from typing import Protocol, TypeVar

from generated.example.models.order_repository_models import (
    OrderLine,
)


@dataclass
class GetOrderResult:
    id: uuid.UUID
    label: str | None
    order_lines: list[OrderLine]


T = TypeVar("T", contravariant=True)


class OrderRepositoryServiceProtocol(Protocol[T]):
    async def create_order(
        self,
        label: str | None,
        *,
        transaction: T | None = None,
    ) -> uuid.UUID: ...
    async def get_order(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> GetOrderResult | None: ...
