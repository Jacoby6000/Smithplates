from unittest.mock import AsyncMock

import pytest
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.testclient import TestClient
from generated.example.chat_api.websocket_routes import SendRoomMessageInputMessage, build_websocket_router
from generated.example.client_message import _SmithplatesRequest, validate_client_message
from pydantic import TypeAdapter, ValidationError


def test_input_union_validates_nested_models() -> None:
    adapter: TypeAdapter[_SmithplatesRequest] = TypeAdapter(_SmithplatesRequest)
    adapter.validate_python({"ping": {"nonce": "abc"}})
    adapter.validate_python({"join": {"roomId": "abc"}})
    with pytest.raises(ValidationError):
        adapter.validate_python({"join": {"roomId": 42}})
    with pytest.raises(ValidationError):
        adapter.validate_python({"ping": {"nonce": ""}})
    validate_client_message({"ping": {"nonce": ""}})


def test_member_message_validates_fields_without_path_labels() -> None:
    adapter = TypeAdapter(SendRoomMessageInputMessage)
    expected = {"text": "hello", "count": 5, "tags": []}
    assert adapter.validate_python({"text": "hello", "unknown": 1}) == expected
    for invalid in ({"text": ""}, {"text": "hi", "count": None}, {"text": "hi", "tags": ["a", "a"]}):
        with pytest.raises(ValidationError):
            adapter.validate_python(invalid)


def test_handshake_and_frame_defaults() -> None:
    async def handle(websocket: WebSocket, room_id: str, message: SendRoomMessageInputMessage) -> None:
        await websocket.send_json([room_id, message])
        message["tags"].append("changed")

    app = FastAPI()
    handlers = AsyncMock()
    handlers.handle_send_room_message.side_effect = handle
    app.include_router(build_websocket_router(handlers))
    client = TestClient(app)
    for path in ("/channels/0", "/channels/bad", "/rooms/123/send"):
        with pytest.raises(WebSocketDisconnect), client.websocket_connect(path):
            pytest.fail("invalid path accepted")
    with client.websocket_connect("/channels/02"):
        pass
    assert handlers.handle_watch_channel.await_args.kwargs["channel"] == "02"
    with client.websocket_connect("/rooms/abc/send") as socket:
        for _ in range(2):
            socket.send_json({"text": "hi"})
            assert socket.receive_json() == ["abc", {"text": "hi", "count": 5, "tags": []}]
