import asyncio
import os

import httpx
import pytest
from fastapi import FastAPI
from fastapi.exceptions import RequestValidationError, ResponseValidationError
from fastapi.responses import JSONResponse, StreamingResponse
from opentelemetry import baggage, context, trace

from generated.fixture.api.gateway.api_exception_handler import DefaultFallbackApiExceptionHandler
from generated.fixture.api.gateway.apis import items_api
from generated.fixture.api.gateway.apis.items_api import router
from generated.fixture.api.gateway.app_factory import create_app
from generated.fixture.api.gateway.app_services import ApiServices
from generated.fixture.api.item import Item
from generated.fixture.api.missing_item import MissingItem
from generated.fixture.api.unavailable import Unavailable

SECRET = "private-content"
AUTH = ("authorization", f"Bearer {SECRET}")
PARENT = "00-0123456789abcdef0123456789abcdef-1234567890abcdef-01"
TRACER = trace.get_tracer(__name__)


class Service:
    def __init__(self):
        self.auth = []
        self.handlers = {}

    async def verify(self, credential):
        self.auth.append(trace.get_current_span().get_span_context())
        assert not baggage.get_all()
        return credential.value

    async def lookup_item(self, auth, id_, value):
        assert auth.identity == value == SECRET
        self.handlers[id_] = trace.get_current_span().get_span_context()
        with TRACER.start_as_current_span("handwritten"):
            await asyncio.sleep(0)
        return Item(value=value)


def client(service, *, prefix=""):
    services = ApiServices(items_api=service)
    if prefix:
        app = FastAPI(telemetry={"tracing": False, "metrics": False, "logs": False, "auto_configure": False})
        app.state.api_services = services
        app.state.auth_verifier = service
        app.include_router(router, prefix=prefix)
    else:
        app = create_app(services, DefaultFallbackApiExceptionHandler(), service)
    return app, httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test")


def check_spans(telemetry, status, *, error=False, handler=True):
    spans = telemetry.spans()
    server, = [s for s in spans if s.kind == trace.SpanKind.SERVER]
    assert server.instrumentation_scope.name == "smithplates.http.server"
    assert server.attributes["smithplates.service"] == "Gateway"
    assert server.attributes["smithplates.operation"] == "LookupItem"
    assert server.attributes.get("http.response.status_code") == status
    assert server.status.status_code == (trace.StatusCode.ERROR if error else trace.StatusCode.UNSET)
    internal = [s for s in spans if s.name == "Gateway.LookupItem"]
    assert len(internal) == int(handler)
    if handler:
        assert internal[0].kind == trace.SpanKind.INTERNAL
        assert internal[0].parent.span_id == server.context.span_id
    for span in spans:
        assert not span.events
        assert span.status.description is None
        assert SECRET not in span.to_json()
    return server


@pytest.mark.parametrize("prefix", ["", "/v1"])
async def test_parent_and_handwritten_child(telemetry, prefix):
    service = Service()
    _, http = client(service, prefix=prefix)
    async with http:
        response = await http.post(
            f"{prefix}/items/98231", json=SECRET, headers=[AUTH, ("traceparent", PARENT)]
        )
    assert response.status_code == 200
    server = check_spans(telemetry, 200)
    assert server.attributes["http.route"] == prefix + "/items/{id}"
    assert server.parent.is_remote
    assert server.parent.span_id == int(PARENT.split("-")[2], 16)
    assert server.context.trace_id == int(PARENT.split("-")[1], 16)
    assert service.auth == [server.context]
    child, internal, _ = telemetry.spans()
    assert child.name == "handwritten"
    assert child.parent == internal.context == service.handlers[98231]


@pytest.mark.parametrize("parents", [[], ["malformed"], [PARENT, PARENT]])
async def test_clean_root_and_restore(telemetry, parents):
    _, http = client(Service())
    headers = [AUTH, ("baggage", f"remote={SECRET}"), *(("traceparent", p) for p in parents)]
    with TRACER.start_as_current_span("ambient") as ambient:
        token = context.attach(baggage.set_baggage("local", SECRET))
        try:
            async with http:
                response = await http.post("/items/1", json=SECRET, headers=headers)
            assert response.status_code == 200
            assert trace.get_current_span() is ambient
            assert baggage.get_all() == {"local": SECRET}
            server = check_spans(telemetry, 200)
            assert server.parent is None
            assert server.context.trace_id != ambient.get_span_context().trace_id
        finally:
            context.detach(token)


async def test_unsampled_parent(telemetry):
    service = Service()
    _, http = client(service)
    async with http:
        await http.post("/items/1", json=SECRET, headers=[AUTH, ("traceparent", PARENT[:-2] + "00")])
    for current in [*service.auth, service.handlers[1]]:
        assert current.trace_id == int(PARENT.split("-")[1], 16)
        assert not current.trace_flags.sampled
    assert not telemetry.spans()


async def test_concurrent_requests(telemetry):
    service = Service()
    _, http = client(service)
    async with http:
        await asyncio.gather(*(
            http.post(f"/items/{n}", json=SECRET, headers=[AUTH, ("traceparent", f"00-{n:032x}-{n:016x}-01")])
            for n in range(1, 7)
        ))
    assert len(telemetry.spans()) == 18
    for n in range(1, 7):
        child, handler, server = [s for s in telemetry.spans() if s.context.trace_id == n]
        assert server.parent.span_id == n
        assert handler.parent == server.context
        assert child.parent == handler.context == service.handlers[n]


@pytest.mark.parametrize(("case", "status"), [
    ("auth", 401), ("validation", 422), ("missing", 404), ("unavailable", 503),
    ("mapped", 409), ("backend", 403), ("unexpected", None), ("cancelled", None),
])
async def test_completion(telemetry, case, status):
    class Errors(Service):
        async def verify(self, credential):
            if case == "backend":
                raise LookupError(SECRET)
            return await super().verify(credential)

        async def lookup_item(self, auth, id_, value):
            if case == "missing":
                return MissingItem(message=SECRET)
            if case == "unavailable":
                return Unavailable(message=SECRET)
            if case == "mapped":
                raise LookupError(SECRET)
            if case == "cancelled":
                raise asyncio.CancelledError()
            raise RuntimeError(SECRET)

    app, http = client(Errors())

    @app.exception_handler(LookupError)
    async def mapped(request, exc):
        return JSONResponse({}, status_code=status)

    before = trace.get_current_span()
    async with http:
        path = "/items/" + (SECRET if case == "validation" else "1")
        call = http.post(path, json=SECRET, headers=[] if case == "auth" else [AUTH])
        if status is None:
            with pytest.raises(asyncio.CancelledError if case == "cancelled" else RuntimeError):
                await call
        else:
            assert (await call).status_code == status
    assert trace.get_current_span() is before
    check_spans(
        telemetry, status, error=status in (None, 503) or case == "backend",
        handler=case not in ("validation", "auth", "backend"),
    )


@pytest.mark.parametrize("fail", [False, True])
async def test_stream_lifetime(telemetry, fail):
    class Stream(Service):
        async def lookup_item(self, auth, id_, value):
            raise LookupError()

    service = Stream()
    app, http = client(service)

    @app.exception_handler(LookupError)
    async def stream(request, exc):
        async def chunks():
            yield b"first"
            await asyncio.sleep(0)
            assert trace.get_current_span().get_span_context() == service.auth[0]
            assert not any(s.kind == trace.SpanKind.SERVER for s in telemetry.spans())
            if fail:
                raise RuntimeError(SECRET)
            yield b"last"

        return StreamingResponse(chunks())

    before = trace.get_current_span()
    async with http:
        call = http.post("/items/1", json=SECRET, headers=[AUTH])
        if fail:
            with pytest.raises(RuntimeError, match=SECRET):
                await call
        else:
            assert (await call).content == b"firstlast"
    assert trace.get_current_span() is before
    check_spans(telemetry, 200, error=fail)


async def test_method_mismatch(telemetry):
    _, http = client(Service())
    async with http:
        assert (await http.get("/items/1")).status_code == 405
    assert not telemetry.spans()


@pytest.mark.parametrize("request_error", [True, False])
async def test_remapped_validation(telemetry, monkeypatch, request_error):
    app, http = client(Service())
    if not request_error:
        monkeypatch.setattr(items_api, "dispatch_api_response", lambda *_: {})

    @app.exception_handler(RequestValidationError)
    @app.exception_handler(ResponseValidationError)
    async def remap(request, exc):
        return JSONResponse({}, status_code=400)

    def count():
        category = "validation" if request_error else "server"
        return sum(p.value for p in telemetry.points(f"smithplates.http.failures.{category}"))

    before = count()
    async with http:
        path = "/items/invalid" if request_error else "/items/1"
        assert (await http.post(path, json=SECRET, headers=[AUTH])).status_code == 400
    check_spans(telemetry, 400, error=not request_error, handler=not request_error)
    expected = 0 if os.getenv("SMITHPLATES_OTEL_VARIANT") == "traces" else 1
    assert count() == before + expected
