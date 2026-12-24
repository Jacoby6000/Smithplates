import asyncio
import json
from http import HTTPStatus
from typing import get_type_hints

import pytest
from fastapi import FastAPI
from opentelemetry import trace
from pydantic import TypeAdapter
from websockets.asyncio.server import serve
from websockets.exceptions import ConcurrencyError, InvalidStatus

from generated.fixture.api.gateway.client.websocket_client import GatewayWebsocketClient
from generated.fixture.api.gateway.websocket_routes import build_websocket_router, install_websocket_telemetry
from generated.smithplates.codegen import _otel_websocket

WS = "smithplates.websocket."
SECRET = "private-π"
FRAME = '{"value":"private-π"}'


def total(telemetry, name, side, field="value", **labels):
    prefix = WS if name.startswith(WS) else "smithplates.http."
    return sum(
        getattr(point, field)
        for point in telemetry.points(name)
        if point.attributes.get("smithplates.operation") == "ItemEvents"
        and point.attributes[prefix + "side"] == side
        and all(point.attributes[WS + key] == value for key, value in labels.items())
    )


def spans_for(telemetry):
    return [s for s in telemetry.spans() if s.instrumentation_scope.name in ("smithplates.websocket", "test")]


def private(telemetry):
    for span in spans_for(telemetry):
        assert SECRET not in span.to_json()
    for metric in ("messages", "message.size", "errors", "connection.duration", "active_connections"):
        for point in telemetry.points(WS + metric):
            assert SECRET not in str(point.attributes)


class Envelope:
    def encode(self, frame, headers):
        return json.dumps([frame, headers])

    def decode(self, frame):
        return json.loads(frame)


class Echo:
    async def handle_item_events(self, websocket, id_, message):
        with trace.get_tracer("test").start_as_current_span("handler"):
            await asyncio.sleep(0)
            await websocket.send_json(message)


async def dispatch(app, *frames, headers=(), code=1000):
    scope = {
        "type": "websocket",
        "path": "/events/" + SECRET,
        "query_string": b"",
        "headers": headers,
        "scheme": "ws",
    }
    events = iter([
        {"type": "websocket.connect"},
        *({"type": "websocket.receive", "text": frame} for frame in frames),
        {"type": "websocket.disconnect", "code": code, "reason": SECRET},
    ])
    sent = []

    async def read():
        return next(events)

    async def write(event):
        sent.append(event)

    await app(scope, read, write)
    return sent


@pytest.mark.parametrize("middleware", [False, True])
async def test_server(telemetry, middleware):
    app = FastAPI()
    app.include_router(build_websocket_router(Echo()))
    if middleware:
        install_websocket_telemetry(app)
    messages = total(telemetry, WS + "messages", "server")
    size = total(telemetry, WS + "message.size", "server", "sum")
    duration = total(telemetry, WS + "connection.duration", "server", "count")
    parent = b"00-0123456789abcdef0123456789abcdef-0123456789abcdef-01"
    for headers in ([(b"traceparent", parent)], [], [(b"traceparent", b"invalid")]):
        sent = await dispatch(app, FRAME, headers=headers)
        assert sent == [{"type": "websocket.accept", "subprotocol": None, "headers": []},
                        {"type": "websocket.send", "text": FRAME}]
    spans = spans_for(telemetry)
    assert [span.kind for span in spans] == [trace.SpanKind.SERVER, trace.SpanKind.INTERNAL] * 3
    assert spans[0].parent.span_id == int("0123456789abcdef", 16)
    assert all(span.parent is None for span in spans[1:])
    assert total(telemetry, WS + "messages", "server") - messages == 6
    assert total(telemetry, WS + "message.size", "server", "sum") - size == 6 * len(FRAME.encode())
    assert total(telemetry, WS + "connection.duration", "server", "count") - duration == 3
    assert total(telemetry, WS + "active_connections", "server") == 0
    private(telemetry)


async def test_isolated_messages(telemetry):
    app = FastAPI()
    codec = Envelope()
    app.include_router(build_websocket_router(Echo(), carrier=codec))
    install_websocket_telemetry(app)

    def envelope(number):
        return codec.encode(FRAME, {"traceparent": f"00-{number:032x}-{number:016x}-01"})

    results = await asyncio.gather(
        dispatch(app, envelope(1), envelope(2)), dispatch(app, envelope(3), envelope(4))
    )
    replies = [codec.decode(event["text"]) for events in results for event in events[1:]]
    assert [int(headers["traceparent"].split("-")[1], 16) for _, headers in replies] == [1, 2, 3, 4]
    assert all(payload == FRAME for payload, _ in replies)
    for number in range(1, 5):
        spans = [span for span in telemetry.spans() if span.context.trace_id == number]
        send, handler, receive = spans
        assert receive.parent.span_id == number
        assert handler.parent.span_id == receive.context.span_id
        assert send.parent.span_id == handler.context.span_id
    assert not trace.get_current_span().get_span_context().is_valid
    private(telemetry)


async def test_server_cleanup(telemetry):
    class Cancel:
        async def handle_item_events(self, websocket, id_, message):
            await websocket.send_bytes(b"")
            await websocket.send_bytes(b"\x00\xff")
            raise asyncio.CancelledError(SECRET)

    app = FastAPI()
    app.include_router(build_websocket_router(Cancel()))
    errors = total(telemetry, WS + "errors", "server")
    count = total(telemetry, WS + "message.size", "server", "count", direction="send")
    size = total(telemetry, WS + "message.size", "server", "sum", direction="send")
    failures = total(telemetry, "smithplates.http.failures.server", "server")
    with pytest.raises(asyncio.CancelledError):
        await dispatch(app, FRAME)
    for frame in (SECRET, "{}"):
        sent = await dispatch(app, frame)
        assert sent[-1] == {"type": "websocket.close", "code": 1008, "reason": ""}
    await dispatch(app, code=1006)
    assert total(telemetry, WS + "message.size", "server", "count", direction="send") - count == 2
    assert total(telemetry, WS + "message.size", "server", "sum", direction="send") - size == 2
    assert total(telemetry, WS + "errors", "server") - errors == 4
    assert total(telemetry, "smithplates.http.failures.server", "server") == failures
    assert total(telemetry, WS + "active_connections", "server") == 0
    private(telemetry)


async def test_rejected_upgrade(telemetry):
    class Deny:
        def __init__(self, app):
            self.app = app

        async def __call__(self, scope, receive, send):
            await send({"type": "websocket.close", "code": 1008, "reason": SECRET})

    app = FastAPI()
    app.include_router(build_websocket_router(Echo()))
    app.add_middleware(Deny)
    install_websocket_telemetry(app)
    name = "smithplates.http.failures.auth"
    before = {side: total(telemetry, name, side) for side in ("server", "client")}
    await dispatch(app)

    async def unexpected(socket):
        pytest.fail("upgrade succeeded")

    def reject(socket, request):
        return socket.respond(HTTPStatus.FORBIDDEN, SECRET)

    async with serve(unexpected, "127.0.0.1", 0, process_request=reject) as server:
        with pytest.raises(InvalidStatus):
            await client(server).connect_item_events(SECRET)
    for side, initial in before.items():
        assert total(telemetry, name, side) == initial + 1
        assert total(telemetry, WS + "active_connections", side) == 0
    assert len(spans_for(telemetry)) == 2
    assert all(not span.status.is_ok for span in spans_for(telemetry))
    private(telemetry)


async def test_validation_denial(telemetry):
    class Reject:
        def __init__(self, app):
            self.app = app

        async def __call__(self, scope, receive, send):
            await send({"type": "websocket.http.response.start", "status": 422, "headers": []})
            await send({"type": "websocket.http.response.body", "body": SECRET.encode()})

    app = FastAPI()
    app.add_middleware(Reject)
    install_websocket_telemetry(app)
    name = "smithplates.http.failures.validation"
    before = total(telemetry, name, "server")
    duration = total(telemetry, WS + "connection.duration", "server", "count")
    await dispatch(app)
    assert total(telemetry, name, "server") == before + 1
    assert total(telemetry, WS + "connection.duration", "server", "count") == duration
    assert total(telemetry, "http.server.active_requests", "server") == 0
    private(telemetry)


def client(server, carrier=None):
    return GatewayWebsocketClient(f"ws://127.0.0.1:{server.sockets[0].getsockname()[1]}", carrier=carrier)


@pytest.mark.parametrize("carrier", [None, Envelope()])
async def test_client_reconnect(telemetry, carrier):
    requests = []

    async def echo(socket):
        frame = await socket.recv()
        requests.append((socket.request.headers["traceparent"], frame))
        await socket.send(frame)

    messages = total(telemetry, WS + "messages", "client")
    duration = total(telemetry, WS + "connection.duration", "client", "count")
    async with serve(echo, "127.0.0.1", 0) as server:
        gateway = client(server, carrier)
        for _ in range(2):
            async with await gateway.connect_item_events(SECRET) as connection:
                assert total(telemetry, WS + "active_connections", "client") == 1
                await connection.send({"value": SECRET})
                assert [item.value async for item in connection] == [SECRET]
            await connection.close()
    handshakes = [s for s in telemetry.spans() if s.kind == trace.SpanKind.CLIENT]
    assert len(handshakes) == len(requests) == 2
    assert handshakes[0].context.trace_id != handshakes[1].context.trace_id
    for span, (parent, wire) in zip(handshakes, requests):
        assert int(parent.split("-")[2], 16) == span.context.span_id
        assert (carrier.decode(wire)[0] if carrier else wire) == FRAME
    if carrier:
        sends = [s for s in telemetry.spans() if s.kind == trace.SpanKind.PRODUCER]
        receives = [s for s in telemetry.spans() if s.kind == trace.SpanKind.CONSUMER]
        assert len(sends) == len(receives) == 2
        assert all(r.parent.span_id == s.context.span_id for s, r in zip(sends, receives))
    assert total(telemetry, WS + "messages", "client") - messages == 4
    assert total(telemetry, WS + "connection.duration", "client", "count") - duration == 2
    assert total(telemetry, WS + "active_connections", "client") == 0
    private(telemetry)


async def test_duplicate_traceparent(telemetry):
    app = FastAPI()
    app.include_router(build_websocket_router(Echo()))
    parent = b"00-0123456789abcdef0123456789abcdef-0123456789abcdef-01"
    await dispatch(app, headers=[(b"Traceparent", parent), (b"traceparent", parent)])
    handshake, = spans_for(telemetry)
    assert handshake.parent is None


async def test_close_failure_preserves_original_error(telemetry, monkeypatch):
    async def peer(socket):
        await socket.wait_closed()

    async def fail_close():
        raise OSError("cleanup")

    async with serve(peer, "127.0.0.1", 0) as server:
        connection = await client(server).connect_item_events(SECRET)
        with monkeypatch.context() as patch:
            patch.setattr(connection._websocket.socket, "close", fail_close)
            with pytest.raises(ValueError, match="original"):
                async with connection:
                    raise ValueError("original")
            assert total(telemetry, WS + "active_connections", "client") == 1
        await connection.close()
    assert total(telemetry, WS + "active_connections", "client") == 0


async def test_scoped_receive(telemetry):
    codec = Envelope()

    async def peer(socket):
        for number in (1, 2):
            await socket.send(codec.encode(FRAME, {"traceparent": f"00-{number:032x}-{number:016x}-01"}))

    tracer = trace.get_tracer("test")
    async with serve(peer, "127.0.0.1", 0) as server:
        async with await client(server, codec).connect_item_events(SECRET) as connection:
            hints = get_type_hints(type(connection).__init__)
            assert isinstance(connection._websocket, hints["websocket"])
            with tracer.start_as_current_span("caller") as caller:
                async with connection.receive_scoped() as item:
                    assert item.value == SECRET
                    with tracer.start_as_current_span("process"):
                        await asyncio.sleep(0)
                assert trace.get_current_span() is caller
                assert (await connection.receive()).value == SECRET
                assert trace.get_current_span() is caller
    first = [s for s in spans_for(telemetry) if s.context.trace_id == 1]
    process, receive = first
    assert receive.parent.span_id == 1
    assert process.parent.span_id == receive.context.span_id
    second, = [s for s in spans_for(telemetry) if s.context.trace_id == 2]
    assert second.parent.span_id == 2
    private(telemetry)


async def test_idle_close_malformed_and_cancel(telemetry):
    actions = iter(["close", "recover"])

    async def peer(socket):
        action = next(actions)
        if action == "close":
            await socket.close(1011, SECRET)
        else:
            await socket.send(SECRET)
            await socket.send(FRAME)
            await socket.recv()
            await socket.send(FRAME)
        await socket.wait_closed()

    errors = total(telemetry, WS + "errors", "client")
    async with serve(peer, "127.0.0.1", 0) as server:
        gateway = client(server)
        await gateway.connect_item_events(SECRET)
        async with asyncio.timeout(3):
            while total(telemetry, WS + "active_connections", "client"):
                await asyncio.sleep(0.01)
        duration = total(telemetry, WS + "connection.duration", "client", "count")
        async with await gateway.connect_item_events(SECRET) as connection:
            with pytest.raises(ValueError):
                await connection.receive()
            assert (await connection.receive()).value == SECRET
            task = asyncio.create_task(connection.receive())
            await asyncio.sleep(0)
            with pytest.raises(ConcurrencyError):
                await connection.receive()
            task.cancel()
            with pytest.raises(asyncio.CancelledError):
                await task
            assert total(telemetry, WS + "active_connections", "client") == 1
            assert total(telemetry, WS + "connection.duration", "client", "count") == duration
            await connection.send({"value": SECRET})
            assert (await connection.receive()).value == SECRET
    assert total(telemetry, WS + "errors", "client") - errors == 4
    assert total(telemetry, WS + "connection.duration", "client", "count") == duration + 1
    assert total(telemetry, WS + "active_connections", "client") == 0
    private(telemetry)


async def test_metrics_only(telemetry):
    async def peer(socket):
        await socket.send(json.dumps("traceparent" in socket.request.headers))

    messages = total(telemetry, WS + "messages", "client")
    async with serve(peer, "127.0.0.1", 0) as server:
        socket = await _otel_websocket.connect(
            f"ws://127.0.0.1:{server.sockets[0].getsockname()[1]}/events/1",
            "Gateway", "ItemEvents", "/events/{id_}", traces=False, metrics=True, carrier=None,
        )
        assert await socket.receive(TypeAdapter(bool)) is False
        await socket.close()
    assert total(telemetry, WS + "messages", "client") == messages + 1
    assert not telemetry.spans()
