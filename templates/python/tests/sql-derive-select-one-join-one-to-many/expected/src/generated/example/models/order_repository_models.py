# Generated from example#OrderRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Order:
    id: uuid.UUID
    label: str | None


@dataclass
class OrderLine:
    id: uuid.UUID
    order_id: uuid.UUID | None
    sku: str | None
    fulfilled: bool | None
