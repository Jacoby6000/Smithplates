import asyncio
import json
from concurrent.futures import ThreadPoolExecutor
from threading import Barrier

import pytest
from opentelemetry import trace
from opentelemetry.trace.propagation.tracecontext import TraceContextTextMapPropagator

from generated.fixture.api.backend.client import records_client, records_sync_client
from generated.fixture.api.gateway.client import items_client, items_sync_client
from generated.fixture.api.gateway.client.operation_bindings import AuthCredential
from generated.fixture.api.item import Item
from generated.fixture.api.missing_item import MissingItem
from generated.fixture.api.unavailable import Unavailable

http = getattr(records_client, "httpx", None) or records_client.httpx2
BASE = "https://private.example"
DEFAULTS = [
    ("TraceParent", "stale"),
    ("traceparent", "duplicate"),
    ("TraceState", "stale=state"),
    ("X-Custom", "private"),
]


def client_count(telemetry, name):
    return sum(point.value for point in telemetry.points(name)
               if point.attributes["smithplates.http.side"] == "client")


class Credentials:
    def resolve_auth(self, scheme_id):
        return AuthCredential(scheme_id, "private-token")


def parent(index, sampled=True):
    return trace.NonRecordingSpan(trace.SpanContext(
        trace_id=index, span_id=index + 10, is_remote=True,
        trace_flags=trace.TraceFlags(int(sampled)),
        trace_state=trace.TraceState([("vendor", str(index))]),
    ))


@pytest.mark.parametrize("mode", ["sync", "async"])
async def test_concurrent_propagation(mode, telemetry):
    received = {}

    def receive(request):
        index = int(request.url.path.split("/")[-1])
        assert request.headers["authorization"] == "Bearer private-token"
        assert request.headers["x-custom"] == "private"
        assert request.extensions["timeout"]["read"] == 8
        assert json.loads(request.content) == f"private-{index}"
        assert len(request.headers.get_list("traceparent")) == 1
        assert request.headers.get_list("tracestate") == [f"vendor={index}"]
        context = TraceContextTextMapPropagator().extract(request.headers)
        received[index] = trace.get_current_span(context).get_span_context()
        return http.Response(200, json={"value": str(index)})

    options = dict(headers=DEFAULTS, timeout=8)
    if mode == "sync":
        gate = Barrier(2, timeout=5)

        def handler(request):
            gate.wait()
            return receive(request)

        def call(index):
            with trace.use_span(parent(index)) as active:
                assert api.lookup_item(index, f"private-{index}") == Item(value=str(index))
                assert trace.get_current_span() is active

        with http.Client(transport=http.MockTransport(handler), **options) as client:
            original = client.headers.raw
            api = items_sync_client.ItemsApiClient(client, BASE, Credentials())
            with ThreadPoolExecutor(2) as pool:
                list(pool.map(call, [1, 2]))
    else:
        barrier = asyncio.Barrier(2)

        async def async_handler(request):
            await asyncio.wait_for(barrier.wait(), 5)
            return receive(request)

        async def async_call(index):
            with trace.use_span(parent(index)) as active:
                assert await api.lookup_item(index, f"private-{index}") == Item(value=str(index))
                assert trace.get_current_span() is active

        async with http.AsyncClient(transport=http.MockTransport(async_handler), **options) as client:
            original = client.headers.raw
            api = items_client.ItemsApiClient(client, BASE, Credentials())
            await asyncio.gather(async_call(1), async_call(2))

    assert client.headers.raw == original
    assert len(telemetry.spans()) == 2
    for span in telemetry.spans():
        index = span.context.trace_id
        assert span.parent == parent(index).get_span_context()
        assert received[index].trace_id == index
        assert received[index].span_id == span.context.span_id
        assert span.name == "POST /items/{id}"
        assert span.instrumentation_scope.name == "smithplates.http.client"
        assert span.kind == trace.SpanKind.CLIENT
        assert "private" not in span.to_json()


@pytest.mark.parametrize("mode", ["sync", "async"])
@pytest.mark.parametrize(("status", "error", "failure"), [
    (200, None, None),
    (404, None, "client"),
    (503, None, "server"),
    (200, json.JSONDecodeError, "decode"),
    (503, json.JSONDecodeError, "server"),
    (401, http.HTTPStatusError, "auth"),
    (None, http.ReadTimeout, "transport"),
    (None, http.ConnectError, "transport"),
    (None, ValueError, "client"),
])
async def test_root_and_failures(mode, status, error, failure, telemetry):
    def handler(request):
        assert "tracestate" not in request.headers
        assert len(request.headers.get_list("traceparent")) == 1
        if status is None:
            raise error("private")
        if error:
            return http.Response(status, content=b"private")
        return http.Response(status, json={"value" if status == 200 else "message": "private"})

    async def call():
        options = dict(headers=DEFAULTS, transport=http.MockTransport(handler))
        if mode == "sync":
            with http.Client(**options) as client:
                return records_sync_client.RecordsApiClient(client, BASE).get_record(12345)
        async with http.AsyncClient(**options) as client:
            return await records_client.RecordsApiClient(client, BASE).get_record(12345)

    before = trace.get_current_span()
    metric = f"smithplates.http.failures.{failure}" if failure else "smithplates.http.requests"
    count = client_count(telemetry, metric)
    if error:
        with pytest.raises(error) as raised:
            await call()
        if error is http.HTTPStatusError:
            assert raised.value.response.status_code == status
            assert raised.value.response.content == b"private"
    else:
        expected = {200: Item(value="private"), 404: MissingItem(message="private"),
                    503: Unavailable(message="private")}
        assert await call() == expected[status]
    assert trace.get_current_span() is before
    assert client_count(telemetry, metric) == count + 1
    span, = telemetry.spans()
    assert span.parent is None
    assert span.attributes.get("http.response.status_code") == status
    assert span.attributes.get("error.type") == failure
    assert span.status.status_code == (trace.StatusCode.ERROR if failure else trace.StatusCode.UNSET)
    assert not span.events and not span.status.description
    assert "private" not in span.to_json()
    assert "/records/12345" not in span.to_json()


async def test_cancel_in_flight(telemetry):
    started = asyncio.Event()

    async def handler(request):
        started.set()
        await asyncio.Future()

    async def call():
        with trace.use_span(parent(1)) as active:
            try:
                await api.get_record(1)
            finally:
                assert trace.get_current_span() is active

    async with http.AsyncClient(transport=http.MockTransport(handler)) as client:
        api = records_client.RecordsApiClient(client, BASE)
        task = asyncio.create_task(call())
        await asyncio.wait_for(started.wait(), 5)
        task.cancel()
        with pytest.raises(asyncio.CancelledError):
            await task
    span, = telemetry.spans()
    assert span.attributes["error.type"] == "cancelled"
    assert span.status.status_code == trace.StatusCode.ERROR
    assert not span.events and not span.status.description


def test_redirect_keeps_client_auth_and_one_span(telemetry):
    headers = []

    def handler(request):
        assert request.headers["authorization"].startswith("Basic ")
        headers.append(request.headers["traceparent"])
        if request.url.path == "/records/1":
            return http.Response(307, headers={"location": "/redirected"})
        assert request.url.path == "/redirected"
        return http.Response(200, json={"value": "ok"})

    with http.Client(
        auth=("private", "private"), follow_redirects=True, transport=http.MockTransport(handler),
    ) as client:
        assert records_sync_client.RecordsApiClient(client, BASE).get_record(1) == Item(value="ok")
    span, = telemetry.spans()
    assert len(headers) == 2 and headers[0] == headers[1]
    assert span.attributes["http.response.status_code"] == 200


@pytest.mark.parametrize("provider", [True, False])
def test_unsampled_and_no_provider(provider, monkeypatch, telemetry):
    if not provider:
        monkeypatch.setattr(trace, "get_tracer", trace.NoOpTracerProvider().get_tracer)
    requests = []

    def handler(request):
        requests.append(request)
        return http.Response(200, json={"value": "ok"})

    count = client_count(telemetry, "smithplates.http.requests")
    with http.Client(headers=DEFAULTS, transport=http.MockTransport(handler)) as client:
        api = records_sync_client.RecordsApiClient(client, BASE)
        with trace.use_span(parent(2, sampled=False)) as active:
            api.get_record(2)
            assert trace.get_current_span() is active
        if not provider:
            api.get_record(3)
            assert "traceparent" not in requests[1].headers
            assert "tracestate" not in requests[1].headers
    header, = requests[0].headers.get_list("traceparent")
    version, trace_id, span_id, flags = header.split("-")
    assert (version, int(trace_id, 16), flags) == ("00", 2, "00")
    assert (int(span_id, 16) != 12) == provider
    assert requests[0].headers.get_list("tracestate") == ["vendor=2"]
    assert not telemetry.spans()
    assert client_count(telemetry, "smithplates.http.requests") == count + len(requests)
