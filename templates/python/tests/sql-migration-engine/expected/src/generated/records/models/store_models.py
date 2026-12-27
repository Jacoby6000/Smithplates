# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Saved:
    id: uuid.UUID


@dataclass
class Item:
    id: uuid.UUID
    label: str | None
