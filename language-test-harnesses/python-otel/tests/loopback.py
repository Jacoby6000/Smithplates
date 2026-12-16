"""Application wiring shared by the API-only process and SDK tests."""

import asyncio
import os
import socket
from contextlib import AsyncExitStack, asynccontextmanager
from contextvars import copy_context

import httpx
import uvicorn
from opentelemetry import trace

from generated.fixture.api.backend import app_factory as backend
from generated.fixture.api.backend.api_exception_handler import DefaultFallbackApiExceptionHandler
from generated.fixture.api.backend.client.records_client import RecordsApiClient
from generated.fixture.api.backend.client.records_sync_client import RecordsApiClient as SyncRecordsApiClient
from generated.fixture.api.gateway import app_factory as gateway
from generated.fixture.api.gateway import websocket_routes
from generated.fixture.api.item import Item
from generated.fixture.api.missing_item import MissingItem
from generated.fixture.api.unavailable import Unavailable

VARIANT = os.environ.get("SMITHPLATES_OTEL_VARIANT", "default")
if VARIANT == "httpx2":
    import httpx2 as transport
else:
    import httpx as transport

TOKEN = "private-bearer-credential"
PAYLOAD = "private-body-value"
ROW = "private-record-value"


@asynccontextmanager
async def serve(app):
    config = uvicorn.Config(app, ws="websockets-sansio", access_log=False, log_level="warning")
    server = uvicorn.Server(config)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
        task = asyncio.create_task(server.serve(sockets=[listener]))
        try:
            async with asyncio.timeout(10):
                while not server.started:
                    if task.done():
                        await task
                        raise RuntimeError("Loopback server exited during startup")
                    await asyncio.sleep(0.01)
            yield f"http://127.0.0.1:{port}"
        finally:
            server.should_exit = True
            await asyncio.wait_for(task, 10)


class Records:
    def __init__(self, repository):
        self.repository = repository
        self.lock = asyncio.Lock()
        self.contexts = []

    async def get_record(self, id_):
        self.contexts.append(trace.get_current_span().get_span_context())
        if id_ == -1:
            return Unavailable(message=PAYLOAD)
        # The test repository owns a single connection, not a pool.
        async with self.lock:
            record = await self.repository.read_record(id_)
        return Item(value=record.value) if record else MissingItem(message=PAYLOAD)


class Items:
    def __init__(self, client, mode):
        self.client = client
        self.mode = mode

    async def verify(self, credential):
        return "private-identity" if credential.value == TOKEN else None

    async def lookup_item(self, auth, id_, value):
        if id_ == -2:
            raise RuntimeError(value)
        with trace.get_tracer("fixture").start_as_current_span("lookup"):
            if self.mode == "sync":
                loop = asyncio.get_running_loop()
                return await loop.run_in_executor(None, copy_context().run, self.client.get_record, id_)
            return await self.client.get_record(id_)

    async def handle_item_events(self, websocket, id_, message):
        await websocket.send_json(message)

    async def handle_private_events(self, websocket, auth, id_, message):
        assert auth.scheme_id == "smithy.api#httpBearerAuth"
        assert auth.identity == "private-identity"
        await websocket.send_json(message)

    async def handle_optional_events(self, websocket, auth, id_, message):
        if auth is None:
            await websocket.send_json({"value": "anonymous"})
        else:
            await self.handle_private_events(websocket, auth, id_, message)


@asynccontextmanager
async def application(records, mode):
    fallback = DefaultFallbackApiExceptionHandler()
    downstream = backend.create_app(backend.ApiServices(records), fallback)
    async with serve(downstream) as url, AsyncExitStack() as stack:
        if mode == "sync":
            connection = stack.enter_context(transport.Client(trust_env=False))
            client = SyncRecordsApiClient(connection, url)
        else:
            connection = await stack.enter_async_context(transport.AsyncClient(trust_env=False))
            client = RecordsApiClient(connection, url)
        items = Items(client, mode)
        app = gateway.create_app(gateway.ApiServices(items), fallback, items)
        app.include_router(websocket_routes.build_websocket_router(items))
        async with serve(app) as endpoint, httpx.AsyncClient(base_url=endpoint, trust_env=False) as caller:
            yield caller


async def lookup(caller, key, parent=None, token=TOKEN):
    headers = {"Authorization": f"Bearer {token}"}
    if parent is not None:
        headers["traceparent"] = parent
    return await caller.post(f"/items/{key}", json=PAYLOAD, headers=headers)
