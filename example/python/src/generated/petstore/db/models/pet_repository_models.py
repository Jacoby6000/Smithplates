# Generated from petstore.db#PetRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass
from datetime import datetime

from generated.petstore.db.order_priority import OrderPriority
from generated.petstore.db.order_status import OrderStatus
from generated.petstore.db.pet_species import PetSpecies
from generated.petstore.db.pet_status import PetStatus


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
class CreatePetRecordOutput:
    id: uuid.UUID


@dataclass
class UpdatePetRecordOutput:
    updated: bool


@dataclass
class DeletePetRecordOutput:
    deleted: bool


@dataclass
class Category:
    id: uuid.UUID
    name: str
    store_id: uuid.UUID


@dataclass
class Order:
    id: uuid.UUID
    label: str
    status: OrderStatus
    priority: OrderPriority
    created_at: datetime
    updated_at: datetime


@dataclass
class OrderLine:
    id: int
    order_id: uuid.UUID
    pet_id: str
    quantity: int
    unit_price_cents: int
    fulfillment: FulfillmentState


@dataclass
class Owner:
    id: uuid.UUID
    full_name: str
    mailing_address: PostalAddress
    created_at: datetime


@dataclass
class Pet:
    id: uuid.UUID
    name: str
    status: PetStatus
    species: PetSpecies
    category_id: uuid.UUID
    owner_id: uuid.UUID | None
    tag_count: int
    tags: PetTags
    featured_attribute: PetHighlight
    photo: bytes | None
    adopted_at: datetime | None
    created_at: datetime
    updated_at: datetime


@dataclass
class PetHighlight:
    name: str
    color: str


@dataclass
class PetProfile:
    id: uuid.UUID
    biography: str
    pet_id: uuid.UUID


@dataclass
class PetTags:
    items: list[str]


@dataclass
class PostalAddress:
    street: str
    city: str
    postal_code: str


@dataclass
class Store:
    id: uuid.UUID
    name: str
