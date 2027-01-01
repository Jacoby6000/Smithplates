"""Generated WebSocket boundaries. Client transport requires websockets >= 15."""

from __future__ import annotations

import asyncio
import json
from collections.abc import AsyncIterator, Iterable, Iterator, Mapping
from contextlib import asynccontextmanager, contextmanager, nullcontext
from contextvars import Context
from functools import cache
from time import monotonic
from typing import TYPE_CHECKING, Protocol, TypeVar

from opentelemetry import context, metrics

from . import _otel, _otel_http

if TYPE_CHECKING:
    from pydantic import TypeAdapter
    from starlette.types import ASGIApp, Message, Receive, Scope, Send
    from starlette.websockets import WebSocket
    from websockets.asyncio.client import ClientConnection

_SCOPE = "smithplates.websocket"
_SESSION = "smithplates.websocket.session"
_T = TypeVar("_T")
Frame = str | bytes


class Carrier(Protocol):
    """Explicit application codec for protocols that reserve trace metadata."""

    def encode(self, frame: Frame, headers: dict[str, str]) -> Frame: ...

    def decode(self, frame: Frame) -> tuple[Frame, dict[str, str]]: ...


class _Instruments:
    def __init__(self) -> None:
        meter = metrics.get_meter(_SCOPE)
        self.active = meter.create_up_down_counter(f"{_SCOPE}.active_connections", unit="{connection}")
        self.duration = meter.create_histogram(f"{_SCOPE}.connection.duration", unit="s")
        self.messages = meter.create_counter(f"{_SCOPE}.messages", unit="{message}")
        self.size = meter.create_histogram(f"{_SCOPE}.message.size", unit="By")
        self.errors = meter.create_counter(f"{_SCOPE}.errors", unit="{error}")


@cache
def _instruments() -> _Instruments:
    return _Instruments()


def _closed(code: int | None) -> str:
    return "closed" if code in (1000, 1001, 1005) else "disconnect"


def _outcome(error: BaseException) -> str:
    if isinstance(error, asyncio.CancelledError):
        return "cancelled"
    if isinstance(error, OSError):
        return "transport"
    return "error"


def _parent(fields: Iterable[tuple[str, str]]) -> context.Context:
    headers: dict[str, str] = {}
    for name, value in fields:
        key = name.lower()
        if key == "traceparent" and key in headers:
            return _otel.extract({})
        if key in ("traceparent", "tracestate"):
            headers[key] = value
    return _otel.extract(headers)


class _Session:
    def __init__(
        self, side: _otel_http.Side, service: str, operation: str, route: str,
        *, traces: bool, metrics: bool, carrier: Carrier | None = None,
    ) -> None:
        self.http = _otel_http.Observation(side, service, operation, route, "GET", metrics=metrics)
        self.labels = {
            "smithplates.websocket.side": side,
            "smithplates.service": service,
            "smithplates.operation": operation,
        }
        self.traces = traces
        self.carrier = carrier if traces else None
        self.instruments = _instruments() if metrics else None
        self.handshake: _otel.trace.Span | None = None
        self.pending = True
        self.started: float | None = None

    def upgrade(self, status: int | None = None, cause: _otel_http.Cause | None = None) -> None:
        if not self.pending:
            return
        self.pending = False
        self.http.status = status
        self.http.cause = cause
        failure = self.http.finish()
        if self.handshake is not None:
            if status is not None:
                self.handshake.set_attribute("http.response.status_code", status)
            if failure:
                self.handshake.set_status(_otel.trace.StatusCode.ERROR)
                self.handshake.set_attribute("error.type", failure)
            self.handshake.end()
            self.handshake = None
        if status == 101 and not failure:
            self.started = monotonic()
            if self.instruments:
                self.instruments.active.add(1, self.labels)

    def finish(self, outcome: str = "closed") -> None:
        if self.started is None:
            return
        elapsed = monotonic() - self.started
        self.started = None
        if self.instruments:
            labels = {**self.labels, "smithplates.websocket.outcome": outcome}
            self.instruments.active.add(-1, self.labels)
            self.instruments.duration.record(elapsed, labels)
            if outcome != "closed":
                self.instruments.errors.add(1, labels)

    def error(self, outcome: str) -> None:
        if self.labels["smithplates.websocket.side"] == "server":
            self.finish(outcome)
        elif self.instruments:
            self.instruments.errors.add(1, {**self.labels, "smithplates.websocket.outcome": outcome})

    def frame(self, direction: str, frame: Frame) -> None:
        if self.instruments:
            labels = {**self.labels, "smithplates.websocket.direction": direction}
            size = len(frame.encode("utf-8")) if isinstance(frame, str) else len(frame)
            self.instruments.messages.add(1, labels)
            self.instruments.size.record(size, labels)

    async def frames(self, socket: WebSocket) -> AsyncIterator[Frame]:
        while self.started is not None:
            event = await socket.receive()
            if event["type"] == "websocket.disconnect":
                break
            yield _data(event)

    @contextmanager
    def incoming(self, frame: Frame) -> Iterator[Frame]:
        if self.carrier is None:
            # Frameworks can have a connection-wide current span. Unrelated
            # messages must not inherit it, even without a message codec.
            token = context.attach(context.Context()) if self.traces else None
            try:
                yield frame
            finally:
                if token is not None:
                    context.detach(token)
            return
        try:
            payload, headers = self.carrier.decode(frame)
            parent = _parent(headers.items())
        except Exception:
            self.error("decode")
            raise
        with _otel.span(_SCOPE, "websocket receive", _otel.trace.SpanKind.CONSUMER, self.labels, context=parent):
            yield payload

    def validate(self, payload: Frame, adapter: TypeAdapter[_T]) -> _T:
        try:
            return adapter.validate_python(json.loads(payload))
        except Exception:
            self.error("decode")
            raise

    @contextmanager
    def outgoing(self, frame: Frame) -> Iterator[Frame]:
        if self.carrier is None:
            yield frame
            return
        with _otel.span(_SCOPE, "websocket send", _otel.trace.SpanKind.PRODUCER, self.labels):
            headers: dict[str, str] = {}
            _otel.inject(headers)
            yield self.carrier.encode(frame, headers)


# Keep monitors alive even if the application drops its connection handle.
_monitors: set[asyncio.Task[None]] = set()


class _Client:
    def __init__(self, socket: ClientConnection, session: _Session) -> None:
        self.socket = socket
        self.session = session
        task = asyncio.create_task(self._monitor(), context=Context())
        _monitors.add(task)
        task.add_done_callback(_monitors.discard, context=Context())

    async def _monitor(self) -> None:
        try:
            await self.socket.wait_closed()
        except asyncio.CancelledError:
            self.session.finish("cancelled")
            raise
        except Exception:
            self.session.finish("transport")
        else:
            self.session.finish(_closed(self.socket.close_code))

    @asynccontextmanager
    async def _io(self) -> AsyncIterator[None]:
        from websockets.exceptions import ConnectionClosed

        try:
            yield
        except ConnectionClosed:
            self.session.finish(_closed(self.socket.close_code))
            raise
        except (Exception, asyncio.CancelledError) as error:
            self.session.error(_outcome(error))
            raise

    async def send(self, frame: Frame) -> None:
        async with self._io():
            with self.session.outgoing(frame) as wire:
                await self.socket.send(wire)
                self.session.frame("send", wire)

    @asynccontextmanager
    async def receive_scoped(self, adapter: TypeAdapter[_T]) -> AsyncIterator[_T]:
        async with self._io():
            wire = await self.socket.recv()
            self.session.frame("receive", wire)
        with self.session.incoming(wire) as payload:
            yield self.session.validate(payload, adapter)

    async def receive(self, adapter: TypeAdapter[_T]) -> _T:
        async with self.receive_scoped(adapter) as message:
            return message

    async def close(self) -> None:
        async with self._io():
            await self.socket.close()
        self.session.finish(_closed(self.socket.close_code))


async def connect(
    url: str, service: str, operation: str, route: str,
    *, traces: bool, metrics: bool, carrier: Carrier | None, headers: Mapping[str, str] | None = None,
) -> _Client:
    from websockets.asyncio.client import connect as open_socket
    from websockets.exceptions import InvalidStatus

    session = _Session("client", service, operation, route, traces=traces, metrics=metrics, carrier=carrier)
    span = (
        _otel.span(_SCOPE, f"GET {route}", _otel.trace.SpanKind.CLIENT, session.labels)
        if traces else nullcontext()
    )
    try:
        with span as current:
            headers = dict(headers or {})
            if traces:
                _otel.inject(headers)
            socket = await open_socket(url, additional_headers=headers)
            if current is not None:
                current.set_attribute("http.response.status_code", 101)
    except InvalidStatus as error:
        status = error.response.status_code
        session.upgrade(status, "transport" if status < 400 else None)
        raise
    except BaseException as error:
        session.upgrade(cause="cancelled" if isinstance(error, asyncio.CancelledError) else "transport")
        raise
    session.upgrade(101)
    return _Client(socket, session)


def _data(message: Message) -> Frame:
    frame: Frame = message["text"] if message.get("text") is not None else message["bytes"]
    return frame


@asynccontextmanager
async def _server(
    scope: Scope, receive: Receive, send: Send, service: str, operation: str, route: str,
    *, traces: bool, metrics: bool,
) -> AsyncIterator[tuple[Receive, Send]]:
    session = _Session("server", service, operation, route, traces=traces, metrics=metrics)
    scope[_SESSION] = session

    async def read() -> Message:
        event = await receive()
        if event["type"] == "websocket.receive":
            session.frame("receive", _data(event))
        elif event["type"] == "websocket.disconnect":
            session.upgrade(cause="cancelled")
            session.finish(_closed(event.get("code")))
        return event

    async def write(event: Message) -> None:
        kind = event["type"]
        if kind == "websocket.send":
            try:
                with session.outgoing(_data(event)) as wire:
                    if session.carrier is not None:
                        key = "text" if isinstance(wire, str) else "bytes"
                        event = {"type": kind, key: wire}
                    await send(event)
                    session.frame("send", wire)
            except OSError:
                # Starlette may convert this to a handled WebSocketDisconnect.
                session.finish("transport")
                raise
            return
        await send(event)
        if kind == "websocket.accept":
            session.upgrade(101)
        elif kind == "websocket.http.response.start":
            session.upgrade(event["status"])
        elif kind == "websocket.close":
            validation = event.get("code") == 1008 and isinstance(event.get("reason"), list)
            session.upgrade(403, "validation" if validation else None)
            session.finish(_closed(event.get("code", 1000)))

    try:
        if traces:
            headers = ((k.decode("latin1"), v.decode("latin1")) for k, v in scope["headers"])
            # ASGI middleware may send acceptance in another task. Never leave
            # a context token attached across the application's lifetime.
            session.handshake = _otel.trace.get_tracer(_SCOPE).start_span(
                f"GET {route}", kind=_otel.trace.SpanKind.SERVER,
                context=_parent(headers), attributes=session.labels,
            )
        yield read, write
    except BaseException as error:
        session.upgrade(cause="cancelled" if isinstance(error, asyncio.CancelledError) else "server")
        session.finish(_outcome(error))
        raise
    finally:
        session.upgrade(cause="server")
        session.finish()
        scope.pop(_SESSION, None)


class Middleware:
    """Optional outer boundary for denials before the generated endpoint runs."""

    def __init__(
        self, app: ASGIApp, *, service: str, routes: Mapping[str, str], traces: bool, metrics: bool,
    ) -> None:
        from starlette.routing import compile_path

        self.app = app
        self.service = service
        self.routes = [(compile_path(path)[0], path, op) for path, op in routes.items()]
        self.traces = traces
        self.metrics = metrics

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        if scope["type"] == "websocket" and _SESSION not in scope:
            for pattern, route, operation in self.routes:
                if pattern.fullmatch(scope["path"]):
                    async with _server(
                        scope, receive, send, self.service, operation, route,
                        traces=self.traces, metrics=self.metrics,
                    ) as (read, write):
                        await self.app(scope, read, write)
                    return
        await self.app(scope, receive, send)


@asynccontextmanager
async def endpoint(
    websocket: WebSocket, service: str, operation: str, route: str,
    *, traces: bool, metrics: bool, carrier: Carrier | None,
) -> AsyncIterator[tuple[WebSocket, _Session]]:
    from starlette.websockets import WebSocket

    scope = websocket.scope
    session: _Session
    if _SESSION in scope:
        session = scope[_SESSION]
        session.carrier = carrier if traces else None
        yield websocket, session
    else:
        async with _server(
            scope, websocket.receive, websocket.send, service, operation, route,
            traces=traces, metrics=metrics,
        ) as (read, write):
            session = scope[_SESSION]
            session.carrier = carrier if traces else None
            yield WebSocket(scope, read, write), session
