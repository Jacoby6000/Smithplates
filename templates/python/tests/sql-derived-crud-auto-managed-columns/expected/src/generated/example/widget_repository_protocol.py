# Generated from example#WidgetRepository by sql-service-codegen. Do not edit by hand.
from __future__ import annotations

import uuid
from typing import Protocol, TypeVar

from generated.example.models.widget_repository_models import (
    Widget,
)

T = TypeVar("T", contravariant=True)


class WidgetRepositoryServiceProtocol(Protocol[T]):
    async def create_widget(
        self,
        foo: str | None,
        bar: int | None,
        *,
        transaction: T | None = None,
    ) -> uuid.UUID: ...
    async def get_widget(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> Widget | None: ...
    async def update_widget(
        self,
        foo: str | None,
        bar: int | None,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
    async def delete_widget(
        self,
        id: uuid.UUID,
        *,
        transaction: T | None = None,
    ) -> bool: ...
