import json
from datetime import datetime
from decimal import Decimal
from unittest.mock import AsyncMock

import pytest
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.testclient import TestClient
from generated.example._input_slot import _InputSlot
from generated.example.chat_api.client.websocket_client import ChatStreamConnection, SendRoomMessageConnection
from generated.example.chat_api.websocket_routes import SendRoomMessageInputMessage, build_websocket_router
from generated.example.client_message import (
    ClientMessageJoin,
    ClientMessagePing,
    _SmithplatesRequest,
    validate_client_message,
)
from generated.example.priority import Priority
from generated.example.server_message import ServerMessagePong
from generated.example.slot import Slot
from generated.example.type_adapter import TypeAdapter as Detail
from pydantic import TypeAdapter, ValidationError


def test_input_union_validates_nested_models() -> None:
    adapter: TypeAdapter[_SmithplatesRequest] = TypeAdapter(_SmithplatesRequest)
    adapter.validate_python({"ping-request": {"request-id": "abc"}})
    joined = adapter.validate_python({"join": {"roomId": "abc"}})
    assert isinstance(joined, ClientMessageJoin) and joined.join.Priority is Priority.LOW
    frame = {"join": {"roomId": "abc", "room-priority": 2}}
    assert validate_client_message(frame).model_dump(by_alias=True) == frame
    with pytest.raises(ValidationError):
        adapter.validate_python({"join": {"roomId": 42}})
    with pytest.raises(ValidationError):
        adapter.validate_python({"ping-request": {"request-id": ""}})
    validate_client_message({"ping-request": {"request-id": ""}})


@pytest.mark.asyncio
async def test_union_frame_aliases() -> None:
    socket = AsyncMock()
    connection = ChatStreamConnection(socket)
    frame = {"ping-request": {"request-id": "abc"}}
    await connection.send(validate_client_message(frame))
    sent = json.loads(socket.send.await_args.args[0])
    assert sent == frame
    request: _SmithplatesRequest = TypeAdapter(_SmithplatesRequest).validate_python(sent)
    assert isinstance(request, ClientMessagePing) and request.Ping.nonce == "abc"
    socket.recv.return_value = '{"ping-response":{"nonce":"abc"}}'
    response = await connection.receive()
    assert isinstance(response, ServerMessagePong) and response.pong.nonce == "abc"
    assert response.model_dump(by_alias=True) == {"ping-response": {"nonce": "abc"}}


def test_member_message_validates_fields_without_path_labels() -> None:
    adapter = TypeAdapter(SendRoomMessageInputMessage)
    expected = {"text": "hello", "count": 5, "tags": [], "priority": Priority.LOW, "amount": Decimal("1.25")}
    assert adapter.validate_python({"text": "hello"}) == expected
    for invalid in (
        {},
        {"text": ""},
        {"text": "hi", "count": None},
        {"text": "hi", "priority": None},
        {"text": "hi", "amount": None},
        {"text": "hi", "tags": ["a", "a"]},
    ):
        with pytest.raises(ValidationError):
            adapter.validate_python(invalid)


def message_slots(message: SendRoomMessageInputMessage) -> list[Slot | None] | None:
    return message.get("slots")


@pytest.mark.asyncio
async def test_frame_keys_round_trip_without_path_labels() -> None:
    socket = AsyncMock()
    await SendRoomMessageConnection(socket).send(
        {"text": "hi", "id_": "1", "sent_by": "Ada", "reply_to": "2", "escaped": "3"}
    )
    frame = json.loads(socket.send.await_args.args[0])
    assert frame == {"text": "hi", "id": "1", "sentBy": "Ada", "reply-to": "2", "a\rb\0c": "3"}
    adapter = TypeAdapter(SendRoomMessageInputMessage)
    message = adapter.validate_python(frame)
    assert (message["id_"], message["sent_by"], message["reply_to"]) == ("1", "Ada", "2")
    assert message["escaped"] == "3"
    with pytest.raises(ValidationError):
        adapter.validate_python({**frame, "reply-to": ""})


def test_allowed_extras_cannot_shadow_frame_members() -> None:
    async def echo(websocket: WebSocket, room_id: str, message: SendRoomMessageInputMessage) -> None:
        await websocket.send_text(message["text"])

    app = FastAPI()
    handlers = AsyncMock()
    handlers.handle_send_room_message.side_effect = echo
    app.include_router(build_websocket_router(handlers))
    client = TestClient(app)
    for keys in ({"reply_to": ""}, {"reply-to": "ok", "reply_to": 42}):
        with client.websocket_connect("/rooms/abc/send") as ws:
            ws.send_json({"text": "hi", **keys})
            with pytest.raises(WebSocketDisconnect) as closed:
                ws.receive_text()
            assert closed.value.code == 1008
    handlers.handle_send_room_message.assert_not_awaited()
    with client.websocket_connect("/rooms/abc/send") as ws:
        ws.send_json({"text": "hi", "reply-to": "ok", "unknown": 1})
        assert ws.receive_text() == "hi"
    message = handlers.handle_send_room_message.await_args.kwargs["message"]
    assert message["reply_to"] == "ok" and message["unknown"] == 1


def test_malformed_frames_close_without_echoing_input() -> None:
    app = FastAPI()
    handlers = AsyncMock()
    app.include_router(build_websocket_router(handlers))
    client = TestClient(app)
    for frame in ("private", '{"count":"private"}', "[" * 2000):
        with client.websocket_connect("/rooms/abc/send") as ws:
            ws.send_text(frame)
            assert ws.receive() == {"type": "websocket.close", "code": 1008, "reason": ""}
    handlers.handle_send_room_message.assert_not_awaited()


@pytest.mark.asyncio
async def test_timestamp_alias_round_trip() -> None:
    socket = AsyncMock()
    at = datetime(2026, 1, 2, 3, 4)
    await SendRoomMessageConnection(socket).send(
        {"text": "hi", "at": at, "times": [at], "epoch": 1.5, "detail": Detail(count=2)}
    )
    frame = json.loads(socket.send.await_args.args[0])
    assert frame["at"] == at.isoformat() and frame["times"] == [at.isoformat()]
    message = TypeAdapter(SendRoomMessageInputMessage).validate_python(frame)
    assert message["at"] == at and message["times"] == [at]
    assert message["epoch"] == 1.5
    assert isinstance(message["detail"], Detail) and message["detail"].count == 2


@pytest.mark.asyncio
async def test_sparse_message_round_trip() -> None:
    socket = AsyncMock()
    source = _InputSlot.model_validate({"from": "lobby"})
    await SendRoomMessageConnection(socket).send({"text": "hi", "slots": [None, Slot(count=1)], "source": source})
    frame = json.loads(socket.send.await_args.args[0])
    assert frame["slots"] == [None, {"count": 1}]
    assert frame["source"] == {"from": "lobby"}
    adapter = TypeAdapter(SendRoomMessageInputMessage)
    parsed = adapter.validate_python(frame)
    assert isinstance(parsed["source"], _InputSlot) and parsed["source"].field_from == "lobby"
    slots = message_slots(parsed)
    assert slots is not None and slots[0] is None
    assert isinstance(slots[1], Slot) and slots[1].count == 1
    with pytest.raises(ValidationError):
        adapter.validate_python({"text": "hi", "slots": [None, {"count": "1"}]})


@pytest.mark.asyncio
async def test_client_member_defaults_round_trip() -> None:
    socket = AsyncMock()
    connection = SendRoomMessageConnection(socket)
    await connection.send({"text": "hi"})
    await connection.send({"text": "hi", "priority": Priority.HIGH, "amount": Decimal("2.50")})
    omitted, explicit = [json.loads(call.args[0]) for call in socket.send.await_args_list]
    assert omitted == {"text": "hi"}
    assert explicit == {"text": "hi", "priority": 2, "amount": "2.50"}
    adapter = TypeAdapter(SendRoomMessageInputMessage)
    default = adapter.validate_python(omitted)
    assert default["priority"] is Priority.LOW
    assert default["amount"] == Decimal("1.25")
    supplied = adapter.validate_python(explicit)
    assert supplied["priority"] is Priority.HIGH
    assert supplied["amount"] == Decimal("2.50")


def test_handshake_and_frame_defaults() -> None:
    async def handle(websocket: WebSocket, room_id: str, message: SendRoomMessageInputMessage) -> None:
        await websocket.send_json([room_id, message["text"], message["count"], message["tags"]])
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
            assert socket.receive_json() == ["abc", "hi", 5, []]
