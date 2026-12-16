import pytest
from generated.example.chat_api.websocket_routes import SendRoomMessageInputMessage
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
    assert adapter.validate_python({"text": "hello"}) == {"text": "hello"}
    assert adapter.validate_python({"text": "hello", "unknown": 1}) == {"text": "hello"}
    with pytest.raises(ValidationError):
        adapter.validate_python({"text": ""})
