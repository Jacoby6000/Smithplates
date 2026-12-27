# Generated from example#ShipmentRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

from generated.example.models.shipment_repository_models import (
    DeliveryState,
    PostalAddress,
    Shipment,
)

T = TypeVar("T", contravariant=True)


class ShipmentRepositoryServiceProtocol(Protocol[T]):
    async def create_shipment(
        self,
        label: str,
        destination: PostalAddress,
        state: DeliveryState,
        *,
        transaction: T | None = None,
    ) -> uuid.UUID: ...
    async def get_shipment(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> Shipment | None: ...
    async def update_shipment(
        self,
        label: str,
        destination: PostalAddress,
        state: DeliveryState,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
    async def delete_shipment(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
