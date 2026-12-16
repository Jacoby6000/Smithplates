from __future__ import annotations

from http import HTTPStatus

import pytest
import websockets.version
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.testclient import TestClient
from generated.example.http_exception import HTTPException
from generated.example.stream_api.app_services import AuthContext, AuthCredential
from generated.example.stream_api.client import websocket_client
from generated.example.stream_api.client.operation_bindings import AuthCredential as ClientCredential
from generated.example.stream_api.client.websocket_client import StreamApiWebsocketClient
from generated.example.stream_api.websocket_routes import build_websocket_router
from websockets.asyncio.server import ServerConnection, serve
from websockets.http11 import Request, Response

PATH = "/user's/stream/news%20feed/channel/apply/verify/check/metadata/role/a/b/c/events/ws"
LABELS = {
    "stream_id": "news feed",
    "auth": "channel",
    "apply_operation_auth": "apply",
    "get_auth_verifier": "verify",
    "authenticate_required_request": "check",
    "_headers": "metadata",
    "_auth": "role",
    "map": "a",
    "tuple": "b",
    "int": "c",
}


class Streams:
    def __init__(self) -> None:
        self.calls: list[tuple[str, str, AuthContext]] = []

    async def verify(self, credential: AuthCredential) -> str | None:
        return "subscriber" if credential.value == "valid" else None

    async def handle_stream_events(
        self,
        websocket: WebSocket,
        auth: AuthContext,
        stream_id: str,
        auth_label: str,
        apply_operation_auth: str,
        get_auth_verifier: str,
        authenticate_required_request: str,
        _headers: str,
        _auth: str,
        map: str,
        tuple: str,
        int: str,
    ) -> None:
        assert (apply_operation_auth, get_auth_verifier, authenticate_required_request) == ("apply", "verify", "check")
        assert (_headers, _auth, map, tuple, int) == ("metadata", "role", "a", "b", "c")
        self.calls.append((stream_id, auth_label, auth))
        await websocket.close()


def test_push_only_handshake_checks_auth_before_accepting() -> None:
    streams = Streams()
    app = FastAPI()
    app.state.auth_verifier = streams
    app.include_router(build_websocket_router(streams))
    client = TestClient(app)
    for headers in ({}, {"Authorization": "Bearer invalid"}):
        with pytest.raises(WebSocketDisconnect) as denied, client.websocket_connect(PATH, headers=headers):
            pytest.fail("Unexpected upgrade")
        assert denied.value.code == 1008
    assert not streams.calls
    with client.websocket_connect(PATH, headers={"Authorization": "Bearer valid"}) as socket:
        assert socket.receive()["type"] == "websocket.close"
    assert streams.calls == [("news feed", "channel", AuthContext("smithy.api#httpBearerAuth", "subscriber"))]


class Provider:
    def resolve_auth(self, scheme_id: str) -> ClientCredential:
        return ClientCredential(scheme_id, "valid")


@pytest.fixture(autouse=True)
def shadow_client_builtins(monkeypatch: pytest.MonkeyPatch) -> None:
    # Message models are imported into the client under their public Smithy names.
    for name in ("map", "tuple", "int", "RuntimeError"):
        monkeypatch.setattr(websocket_client, name, HTTPException, raising=False)


async def test_unsafe_redirect_version_fails_before_connect(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(websockets.version, "version", "16.0")
    client = StreamApiWebsocketClient("invalid-url", auth_provider=Provider())
    with pytest.raises(RuntimeError, match=r"websockets>=17\.4"):
        await client.connect_stream_events(**LABELS)


async def test_cross_origin_redirect_drops_bearer() -> None:
    credentials: list[str | None] = []

    async def receive(socket: ServerConnection) -> None:
        assert socket.request is not None
        credentials.append(socket.request.headers.get("Authorization"))

    def redirect(socket: ServerConnection, request: Request) -> Response:
        assert request.path == PATH
        credentials.append(request.headers.get("Authorization"))
        response = socket.respond(HTTPStatus.FOUND, "")
        response.headers["Location"] = f"ws://127.0.0.1:{target.sockets[0].getsockname()[1]}/"
        return response

    async with (
        serve(receive, "127.0.0.1", 0) as target,
        serve(receive, "127.0.0.1", 0, process_request=redirect) as origin,
    ):
        client = StreamApiWebsocketClient(
            f"ws://127.0.0.1:{origin.sockets[0].getsockname()[1]}", auth_provider=Provider()
        )
        async with await client.connect_stream_events(**LABELS):
            pass
    assert credentials == ["Bearer valid", None]
