# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from dataclasses import dataclass

ExternalId = uuid.UUID
TenantId = uuid.UUID


@dataclass
class Account:
    id: uuid.UUID
    tenant_id: TenantId | None
    external_id: ExternalId | None
