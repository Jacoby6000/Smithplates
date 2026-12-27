# Generated from records#Store by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

from dataclasses import dataclass


@dataclass
class Saved:
    id: str


@dataclass
class Item:
    id: str
    label: str | None
