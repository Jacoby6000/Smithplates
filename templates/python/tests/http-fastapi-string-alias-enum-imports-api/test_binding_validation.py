from unittest.mock import AsyncMock

from fastapi import FastAPI
from fastapi.testclient import TestClient
from generated.example.item_api.app_factory import configure_services
from generated.example.item_api.app_services import ApiServices
from generated.example.item_kind import ItemKind
from generated.example.item_list_output import ItemListOutput
from generated.example.item_output import ItemOutput
from generated.example.item_priority import ItemPriority


def test_pattern_applies_to_alias_on_input_only() -> None:
    app = FastAPI()
    service = AsyncMock()
    service.get_item.return_value = ItemOutput(itemId="legacy")
    configure_services(app, ApiServices(items_api=service, search_api=AsyncMock()))
    client = TestClient(app)
    assert client.get("/items/legacy").status_code == 422
    service.get_item.assert_not_awaited()
    response = client.get("/items/01234567-89ab-cdef-0123-456789abcdef")
    assert response.status_code == 200
    assert response.json() == {"itemId": "legacy"}


def test_query_enums_are_decoded_before_dispatch() -> None:
    app = FastAPI()
    service = AsyncMock()
    service.list_items.return_value = ItemListOutput(items="ok")
    configure_services(app, ApiServices(items_api=service, search_api=AsyncMock()))
    client = TestClient(app)
    assert client.get("/items?kind=unknown").status_code == 422
    assert client.get("/items?priority=99").status_code == 422
    service.list_items.assert_not_awaited()
    assert client.get("/items").status_code == 200
    assert service.list_items.await_args_list[0].kwargs["priority"] is ItemPriority.HIGH
    assert client.get("/items?kind=FILE&priority=1").status_code == 200
    assert service.list_items.await_args.kwargs["kind"] is ItemKind.FILE
    assert service.list_items.await_args.kwargs["priority"] is ItemPriority.LOW
