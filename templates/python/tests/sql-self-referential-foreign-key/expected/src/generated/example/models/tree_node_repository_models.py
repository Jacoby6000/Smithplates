# Generated from example#TreeNodeRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class TreeNode:
    id: uuid.UUID
    label: str | None
    parent_node_id: uuid.UUID | None
