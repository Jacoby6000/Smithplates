from __future__ import annotations

import pytest
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.testclient import TestClient
from generated.example.stream_api.app_services import AuthContext, AuthCredential
from generated.example.stream_api.websocket_routes import build_websocket_router


class Streams:
    def __init__(self) -> None:
        self.calls: list[tuple[str, AuthContext]] = []

    async def verify(self, credential: AuthCredential) -> str | None:
        return "subscriber" if credential.value == "valid" else None

    async def handle_stream_events(self, websocket: WebSocket, auth: AuthContext, stream_id: str) -> None:
        self.calls.append((stream_id, auth))
        await websocket.close()


def test_push_only_handshake_checks_auth_before_accepting() -> None:
    streams = Streams()
    app = FastAPI()
    app.state.auth_verifier = streams
    app.include_router(build_websocket_router(streams))
    client = TestClient(app)
    path = "/streams/news/events/ws"
    for headers in ({}, {"Authorization": "Bearer invalid"}):
        with pytest.raises(WebSocketDisconnect) as denied, client.websocket_connect(path, headers=headers):
            pytest.fail("Unexpected upgrade")
        assert denied.value.code == 1008
    assert not streams.calls
    with client.websocket_connect(path, headers={"Authorization": "Bearer valid"}) as socket:
        assert socket.receive()["type"] == "websocket.close"
    assert streams.calls == [("news", AuthContext("smithy.api#httpBearerAuth", "subscriber"))]
