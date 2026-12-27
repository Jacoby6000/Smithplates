# Generated from example#ProfileRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Bar:
    id: uuid.UUID
    name: str | None


@dataclass
class Profile:
    id: uuid.UUID
    display_name: str | None
    bar_id: uuid.UUID
