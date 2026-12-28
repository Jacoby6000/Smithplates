import json
from datetime import datetime
from uuid import UUID

import pytest
from generated.example.models import shipment_repository_models as models
from generated.example.postgres import shipment_repository_psycopg as postgres
from generated.example.sqlite import shipment_repository_aiosqlite as sqlite
from pydantic import TypeAdapter

pytestmark = [pytest.mark.integration, pytest.mark.sqlite, pytest.mark.postgres]


@pytest.mark.filterwarnings("error")
def test_decoded_column_serializes_without_warnings() -> None:
    decoded = json.loads('{"delivered":"2026-05-01T12:30:00Z"}')
    state = models.validate_delivery_state(decoded)
    assert isinstance(state, models.DeliveryStateDelivered)
    assert state.delivered == datetime.fromisoformat(decoded["delivered"])
    row = models.Shipment(UUID(int=1), "box", models.PostalAddress("Main", "York"), state, state.delivered)
    dumped = TypeAdapter(models.Shipment).dump_python(row, mode="json")
    assert dumped["id"] == str(row.id)
    assert dumped["state"] == decoded


@pytest.mark.parametrize("data", [{}, {"unknown": True}, {"pending": "yes", "delivered": "2026-05-01"}])
def test_discriminator_matches_repository_readers(data: dict[str, object]) -> None:
    for read in (models.validate_delivery_state, sqlite._map_to_DeliveryState, postgres._map_to_DeliveryState):
        with pytest.raises(ValueError, match="unknown DeliveryState discriminator"):
            read(data)


def test_single_known_member_matches_repository_readers() -> None:
    data: dict[str, object] = {"pending": "queued", "unknown": True}
    state = models.validate_delivery_state(data)
    assert state == models.DeliveryStatePending("queued")
    assert state == sqlite._map_to_DeliveryState(data) == postgres._map_to_DeliveryState(data)
