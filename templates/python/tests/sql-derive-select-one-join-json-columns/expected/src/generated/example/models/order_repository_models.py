# Generated from example#OrderRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from datetime import datetime


@dataclass
class FulfillmentStatePending:
    pending: str


@dataclass
class FulfillmentStateShipped:
    shipped: datetime


@dataclass
class FulfillmentStateDelivered:
    delivered: datetime


FulfillmentState = FulfillmentStatePending | FulfillmentStateShipped | FulfillmentStateDelivered


@dataclass
class Order:
    id: uuid.UUID
    label: str


@dataclass
class OrderLine:
    id: uuid.UUID
    order_id: uuid.UUID
    sku: str
    fulfillment: FulfillmentState
    ship_to: PostalAddress


@dataclass
class PostalAddress:
    street: str
    city: str
