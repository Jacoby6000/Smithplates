# Generated from example#BookmarkRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Bookmark:
    id: uuid.UUID
    title: str | None
