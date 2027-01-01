"""Request-local instrumentation for generated FastAPI routes."""

import asyncio
from collections.abc import Callable, Coroutine, Iterator
from contextlib import contextmanager, nullcontext
from typing import Any, TypeVar

from fastapi import Request, Response
from fastapi.exceptions import RequestValidationError, ResponseValidationError
from fastapi.routing import APIRoute
from starlette.exceptions import HTTPException
from starlette.types import Message, Receive, Scope, Send

from . import _otel, _otel_http

_SCOPE = "smithplates.http.server"
_KEY = "smithplates.http.observation"
_Endpoint = TypeVar("_Endpoint", bound=Callable[..., Any])


def operation(
    service: str, name: str, *, traces: bool, metrics: bool
) -> Callable[[_Endpoint], _Endpoint]:
    """Keep modeled identity on the original endpoint across router inclusions."""
    def decorate(endpoint: _Endpoint) -> _Endpoint:
        setattr(endpoint, "_smithplates_operation", (service, name, traces, metrics))
        return endpoint

    return decorate


def handler(service: str, name: str):
    return _otel.span(
        _SCOPE, f"{service}.{name}", _otel.trace.SpanKind.INTERNAL,
        {"smithplates.service": service, "smithplates.operation": name},
    )


@contextmanager
def authentication(request: Request) -> Iterator[None]:
    try:
        yield
    except HTTPException as exc:
        if exc.status_code != 413:
            request.scope[_KEY].cause = "auth" if 400 <= exc.status_code < 500 else "server"
        raise
    except Exception:
        request.scope[_KEY].cause = "server"
        raise


def _carrier(scope: Scope) -> dict[str, str]:
    headers: dict[str, str] = {}
    for key, value in scope.get("headers", ()):
        key = key.lower()
        if key == b"traceparent":
            if "traceparent" in headers:
                return {}
            headers["traceparent"] = value.decode("latin-1")
        elif key == b"tracestate":
            state = value.decode("latin-1")
            if "tracestate" in headers:
                state = headers["tracestate"] + "," + state
            headers["tracestate"] = state
    return headers


class Route(APIRoute):
    def get_route_handler(self) -> Callable[[Request], Coroutine[Any, Any, Response]]:
        dispatch = super().get_route_handler()

        async def observed(request: Request) -> Response:
            try:
                return await dispatch(request)
            except (RequestValidationError, ResponseValidationError) as exc:
                observation = request.scope.get(_KEY)
                if observation is not None and observation.cause is None:
                    observation.cause = "validation" if isinstance(exc, RequestValidationError) else "server"
                raise

        return observed

    async def handle(self, scope: Scope, receive: Receive, send: Send) -> None:
        method = scope["method"]
        identity = getattr(self.endpoint, "_smithplates_operation", None)
        if identity is None or method not in self.methods:
            await super().handle(scope, receive, send)
            return

        service, name, traces, metrics = identity
        # Lazy router inclusion keeps the prefixed template on the effective route.
        effective = scope.get("fastapi", {}).get("effective_route_context")
        route = effective.path_format if getattr(effective, "original_route", None) is self else self.path_format
        boundary = _otel.span(
            _SCOPE, f"{method} {route}", _otel.trace.SpanKind.SERVER,
            {
                "smithplates.service": service,
                "smithplates.operation": name,
                "http.request.method": method,
                "http.route": route,
            },
            context=_otel.extract(_carrier(scope)),
        ) if traces else nullcontext()

        with boundary as span:
            observation = _otel_http.Observation("server", service, name, route, method, metrics=metrics)
            scope[_KEY] = observation
            received = sent = 0

            async def read() -> Message:
                nonlocal received
                message = await receive()
                if message["type"] == "http.request":
                    received += len(message.get("body", b""))
                    if not message.get("more_body"):
                        observation.request_bytes = received
                return message

            async def write(message: Message) -> None:
                nonlocal sent
                await send(message)
                if message["type"] == "http.response.start":
                    observation.status = message["status"]
                elif message["type"] == "http.response.body":
                    sent += len(message.get("body", b""))
                    if not message.get("more_body"):
                        observation.response_bytes = sent

            try:
                await super().handle(scope, read, write)
            except asyncio.CancelledError:
                observation.cause = "cancelled"
                raise
            except BaseException:
                # Outer error middleware may still send a response after this route exits.
                observation.cause = "server"
                raise
            finally:
                scope.pop(_KEY, None)
                failure = observation.finish()
                if span is not None:
                    if observation.status is not None and 100 <= observation.status <= 599:
                        span.set_attribute("http.response.status_code", observation.status)
                    if failure in ("server", "cancelled"):
                        span.set_status(_otel.trace.StatusCode.ERROR)
                        span.set_attribute("error.type", failure)
