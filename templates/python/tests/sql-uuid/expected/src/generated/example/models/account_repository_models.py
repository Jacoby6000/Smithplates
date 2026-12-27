# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass

AccountId = uuid.UUID
ContactId = uuid.UUID


@dataclass
class Created:
    id: uuid.UUID


@dataclass
class Account:
    id: AccountId
    parent: uuid.UUID | None
    token: uuid.UUID
    contacts: list[ContactId]
    external_id: str | None


@dataclass
class Updated:
    updated: bool
