# Generated from example#WidgetRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Category:
    id: uuid.UUID
    name: str | None
    department_id: uuid.UUID


@dataclass
class Department:
    id: uuid.UUID
    name: str | None


@dataclass
class Widget:
    id: uuid.UUID
    title: str | None
    category_id: uuid.UUID
