# Generated from example#AccountRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

from generated.example.models.account_repository_models import (
    Account,
    AccountId,
    ContactId,
    Created,
    Updated,
)

T = TypeVar("T", contravariant=True)


class AccountRepositoryServiceProtocol(Protocol[T]):
    async def create_account(
        self,
        parent: uuid.UUID | None,
        token: uuid.UUID,
        contacts: list[ContactId],
        external_id: str | None,
        *,
        transaction: T | None = None,
    ) -> Created: ...
    async def get_account(
        self,
        id: AccountId,
        *,
        transaction: T | None = None,
    ) -> Account | None: ...
    async def update_account(
        self,
        parent: uuid.UUID | None,
        token: uuid.UUID,
        contacts: list[ContactId],
        external_id: str | None,
        id: AccountId,
        *,
        transaction: T | None = None,
    ) -> Updated: ...
