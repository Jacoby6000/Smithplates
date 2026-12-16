from unittest.mock import AsyncMock

import httpx
import pytest
from fastapi import FastAPI
from generated.example._smithplates_request import _SmithplatesRequest
from generated.example.widget_api.app_factory import configure_services
from generated.example.widget_api.app_services import ApiServices
from generated.example.widget_api.client.widgets_client import WidgetsApiClient
from generated.example.widget_summary import WidgetSummary


@pytest.mark.asyncio
async def test_public_request_name_keeps_response_and_client_unconstrained() -> None:
    app = FastAPI()
    service = AsyncMock()
    service.get_result.return_value = _SmithplatesRequest(result=0)
    service.echo_result.side_effect = lambda _smithplates_request: _smithplates_request
    configure_services(app, ApiServices(widgets_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test") as transport:
        client = WidgetsApiClient(transport, "http://test")
        result = await client.get_result()
        assert type(result) is _SmithplatesRequest and result.result == 0
        for invalid in ({"result": 0}, {"result": "1"}, {"child": {"result": 0}}):
            assert (await transport.post("/result", json=invalid)).status_code == 422
        service.echo_result.assert_not_awaited()
        response = await transport.post("/result", json={"result": 1, "ignored": True})
        assert response.status_code == 200
        assert response.json()["result"] == 1 and "ignored" not in response.json()


@pytest.mark.asyncio
async def test_nested_union_uses_request_export() -> None:
    app = FastAPI()
    service = AsyncMock()
    service.create_widget.return_value = WidgetSummary(widgetId="1", name="new", description="test")
    configure_services(app, ApiServices(widgets_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test") as transport:
        previous = {"result": 0}
        body = {"name": "new", "description": "test", "source": {"previous": previous}}
        assert (await transport.post("/widgets", json=body)).status_code == 422
        service.create_widget.assert_not_awaited()
        previous["result"] = 1
        assert (await transport.post("/widgets", json=body)).status_code == 201
