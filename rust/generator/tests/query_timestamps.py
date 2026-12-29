"""Check the standalone HTTPX and HTTPX2 packages after strict mypy."""

import asyncio
import sys
from datetime import UTC, datetime, timedelta, timezone
from typing import get_type_hints

import pytest
from generated.events.__empty__ import __empty__ as Empty
from generated.events.busy import Busy
from generated.events.bytes import bytes as BytesModel
from generated.events.calendar.client import client_response
from generated.events.calendar.client.events_client import EventsApiClient as AsyncEvents
from generated.events.calendar.client.events_sync_client import EventsApiClient as SyncEvents
from generated.events.calendar.client.metadata_client import MetadataApiClient as AsyncMetadata
from generated.events.calendar.client.metadata_sync_client import MetadataApiClient as SyncMetadata
from generated.events.calendar.client.operation_bindings import OPERATION_HTTP_BINDINGS
from generated.events.calendar.model_validation import validate_api_model
from generated.events.client_response_error import ClientResponseError as ErrorModel
from generated.events.dataclass import dataclass as Metadata
from generated.events.get_item_binding import get_item_binding
from generated.events.headers_output import HeadersOutput
from generated.events.id import id_ as Color
from generated.events.item_binding import ItemBinding, validate_item_binding
from generated.events.missing import Missing
from generated.events.parse_client_response import parse_client_response as ParserModel
from generated.events.response_binding import ResponseBinding as BindingModel
from generated.events.summary_output import SummaryOutput
from generated.paths.details.result import Result
from generated.paths.model__path___ import __path__ as PathModel
from generated.sample.choices.client import client_response as choices
from generated.sample.choices.client.choices_client import ChoicesApiClient as AsyncChoices
from generated.sample.choices.client.choices_sync_client import ChoicesApiClient as SyncChoices
from generated.sample.id import id_Label as Label
from generated.smithplates.codegen.http.bindings import ResponseVariantBinding, responses
from pydantic import ValidationError

if sys.argv[1] == "httpx2":
    import httpx2 as httpx
else:
    import httpx


async def check() -> None:
    dates = [datetime(2025, 1, 1, tzinfo=UTC), datetime(2025, 1, 2, 1, tzinfo=timezone(timedelta(hours=2)))]
    http_dates = ["Wed, 01 Jan 2025 00:00:00 GMT", "Wed, 01 Jan 2025 23:00:00 GMT"]
    requests: list[httpx.QueryParams] = []
    status = 200

    def capture(request: httpx.Request) -> httpx.Response:
        if status == 404:
            return httpx.Response(404, json={"key": "gone"})
        if status == 503:
            return httpx.Response(503, json={"retry": 5})
        if status == 204:
            return httpx.Response(204)
        if request.url.path in ("/lookup", "/find", "/choice"):
            return httpx.Response(200, json={"label": "abc"})
        if request.url.path == "/color":
            return httpx.Response(200, json="red")
        if request.url.path == "/headers":
            return httpx.Response(200)
        if request.url.path == "/bytes":
            return httpx.Response(200, json={"data": "text"})
        if request.url.path in ("/file", "/download"):
            return httpx.Response(200, content=b"raw")
        if request.url.path in ("/summary", "/item", "/detail", "/binding", "/parser", "/empty", "/metadata", "/path"):
            return httpx.Response(200, json={"count": 2})
        if request.url.path.startswith("/files/"):
            assert request.url.raw_path == b"/files/first%20item/second%20item", request.url
            return httpx.Response(200, json={"count": 2})
        if request.url.path.startswith("/items/"):
            assert request.url.raw_path == b"/items/first%20item?item=second&item=third"
            return httpx.Response(200, json={"count": 2})
        assert request.url.path == "/events"
        if not request.url.params:
            return httpx.Response(500)
        requests.append(request.url.params)
        return httpx.Response(204)

    expected = SummaryOutput(count=2)
    assert validate_api_model(SummaryOutput | int, {"count": 2}) == expected
    choice = validate_item_binding({"label": "abc"})
    missing = Missing(key="gone")
    busy = Busy(retry=5)
    response = httpx.Response(200, json={"label": "abc"}, request=httpx.Request("GET", "https://example.com"))
    assert client_response.__name__ == "generated.events.calendar.client.client_response"
    assert "__empty__" not in vars(client_response)
    assert client_response.validate_item_binding is client_response.find_item_binding
    assert client_response.create_item_binding is not client_response.find_item_binding
    created = httpx.Response(201, json={"label": "abc"}, request=response.request)
    assert client_response.create_item_binding.parse(created) == choice
    with pytest.raises(KeyError):
        client_response.find_item_binding.parse(created)
    assert client_response.validate_item_binding.operation is OPERATION_HTTP_BINDINGS["ValidateItem"]
    assert client_response.parse_client_response(response, OPERATION_HTTP_BINDINGS["validate_item"]) == choice
    color = httpx.Response(200, json="red", request=response.request)
    assert {"id"} == client_response._ENUM_RESPONSES
    for module, binding, wire, expected_model in (
        (client_response, client_response.get_color_binding, color, Color.RED),
        (choices, choices.get_choice_binding, response, Label(label="abc")),
    ):
        operation = binding.operation
        assert operation.type_name_for_status(200) == "id"
        for value in (binding.parse(wire), module.parse_client_response(wire, operation)):
            assert type(value) is type(expected_model) and value == expected_model
            assert operation.variant_for(value) is operation.variant_for_status(200)
    assert isinstance(client_response.get_binding_binding, client_response.ResponseBinding)
    detail = httpx.Response(200, json={"count": 2}, request=response.request)
    assert client_response.get_path_binding.parse(detail) == PathModel(count=2)
    assert OPERATION_HTTP_BINDINGS["__summary__"] is OPERATION_HTTP_BINDINGS["__Summary__"]
    assert client_response.parse_client_response(detail, OPERATION_HTTP_BINDINGS["__Summary__"]) == ErrorModel(count=2)
    unknown = responses(ResponseVariantBinding("Unknown", 200, "application/json"))
    with pytest.raises(client_response.ClientResponseError, match="Unknown generated API model type 'Unknown'"):
        client_response.parse_client_response(detail, unknown)
    assert client_response.parse_client_response(detail, OPERATION_HTTP_BINDINGS["get_empty"]) == Empty(count=2)
    for binding in (client_response.get_empty_binding, client_response.read_empty_binding):
        operation = binding.operation
        model = binding.parse(detail)
        assert model == Empty(count=2)
        assert operation.type_name_for_status(200) == "events#__empty__"
        assert operation.variant_for(model) is operation.variant_for_status(200)
    assert client_response.get_empty_binding.operation.variant_for(None).status_code == 204
    with pytest.raises(TypeError):
        client_response.read_empty_binding.operation.variant_for(None)
    server = responses(ResponseVariantBinding("__empty__", 200, "application/json"))
    assert server.variant_for(Empty(count=2)) is server.variant_for_status(200)
    empty = httpx.Response(204, request=response.request)
    for key in ("search", "get_empty", "validate_item"):
        assert client_response.parse_client_response(empty, OPERATION_HTTP_BINDINGS[key]) is None
    assert client_response.filter_items_binding is client_response.summary_binding
    unavailable = httpx.Response(503, json={"retry": 5}, request=response.request)
    for key in ("headers", "file", "download"):
        assert client_response.parse_client_response(unavailable, OPERATION_HTTP_BINDINGS[key]) == busy
    assert (
        client_response.parse_client_response(response, OPERATION_HTTP_BINDINGS["file"], blob_status=200)
        == response.content
    )
    with pytest.raises(ValidationError):
        client_response.summary_binding.parse(response)
    with httpx.Client(transport=httpx.MockTransport(capture)) as client:
        sync = SyncEvents(client, "https://example.com")
        assert sync.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0]) is None
        assert sync.summary() == expected
        metadata = SyncMetadata(client, "https://example.com")
        assert metadata.get_metadata() == Metadata(count=2)
        assert metadata.get_path() == PathModel(count=2)
        assert metadata.read("first item", "second item") == Result(count=2)
        assert sync.__summary__() == ErrorModel(count=2)
        assert sync.get_binding() == BindingModel(count=2)
        assert sync.get_parser() == ParserModel(count=2)
        assert sync.get_empty() == Empty(count=2)
        assert sync.filter_items("first item", ["second", "third"]) == expected
        assert sync.get_item() == get_item_binding(count=2)
        with pytest.raises(httpx.HTTPStatusError):
            sync.search()
        assert sync.headers() == HeadersOutput()
        assert sync.validate_item() == sync.find_item() == choice
        assert sync.get_color() is Color.RED
        assert SyncChoices(client, "https://example.com").get_choice() == Label(label="abc")
        assert sync.read_bytes() == BytesModel(data="text")
        assert sync.file() == b"raw"
        with sync.download() as chunks:
            assert b"".join(chunks) == b"raw"
        status = 404
        assert sync.validate_item() == sync.find_item() == sync.file() == missing
        with sync.download() as error:
            assert error == missing
        status = 503
        assert sync.headers() == sync.file() == busy
        with sync.download() as error:
            assert error == busy
        status = 204
        assert sync.get_empty() is None
        assert sync.validate_item() is None
        with pytest.raises(KeyError):
            sync.summary()
        status = 200
    async with httpx.AsyncClient(transport=httpx.MockTransport(capture)) as async_client:
        events = AsyncEvents(async_client, "https://example.com")
        assert (
            await events.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0]) is None
        )
        assert await events.summary() == expected
        async_metadata = AsyncMetadata(async_client, "https://example.com")
        assert await async_metadata.get_metadata() == Metadata(count=2)
        assert await async_metadata.get_path() == PathModel(count=2)
        assert await async_metadata.read("first item", "second item") == Result(count=2)
        assert await events.__summary__() == ErrorModel(count=2)
        assert await events.get_binding() == BindingModel(count=2)
        assert await events.get_parser() == ParserModel(count=2)
        assert await events.get_empty() == Empty(count=2)
        assert await events.filter_items("first item", ["second", "third"]) == expected
        assert await events.get_item() == get_item_binding(count=2)
        with pytest.raises(httpx.HTTPStatusError):
            await events.search()
        assert await events.headers() == HeadersOutput()
        assert await events.validate_item() == await events.find_item() == choice
        assert await events.get_color() is Color.RED
        assert await AsyncChoices(async_client, "https://example.com").get_choice() == Label(label="abc")
        assert await events.read_bytes() == BytesModel(data="text")
        assert await events.file() == b"raw"
        async with events.download() as stream:
            assert [chunk async for chunk in stream] == [b"raw"]
        status = 404
        assert await events.validate_item() == await events.find_item() == await events.file() == missing
        async with events.download() as failure:
            assert failure == missing
        status = 503
        assert await events.headers() == await events.file() == busy
        async with events.download() as failure:
            assert failure == busy
        status = 204
        assert await events.get_empty() is None
        assert await events.validate_item() is None

    assert len(requests) == 2
    for query in requests:
        assert query.get_list("at") == http_dates, query
        assert query.get_list("before") == http_dates, query
        assert query.get_list("epoch") == ["0.5", "10.0"], query
        assert query.get_list("time") == [date.isoformat() for date in dates], query
        assert query.get_list("since") == http_dates[:1], query

    for client_type in (SyncEvents, AsyncEvents):
        hints = get_type_hints(client_type.search)
        assert hints["return"] is type(None)
        assert get_type_hints(client_type.summary)["return"] is SummaryOutput
        assert get_type_hints(client_type.validate_item)["return"] == ItemBinding | Missing | None
        assert hints["dates"] == hints["deadlines"] == hints["times"] == list[datetime] | None
        assert hints["seconds"] == list[float] | None
        assert hints["since"] == datetime | None


asyncio.run(check())
