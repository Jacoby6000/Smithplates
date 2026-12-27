# Generated from example#CategoryRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Category:
    id: uuid.UUID
    name: str | None
    parent_category_id: uuid.UUID | None


@dataclass
class CategoryItem:
    id: uuid.UUID
    category_id: uuid.UUID | None
    label: str | None
