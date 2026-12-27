# Generated from example#RecordRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass


@dataclass
class Record:
    id: uuid.UUID
    metadata: object
