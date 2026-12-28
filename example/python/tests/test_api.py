"""End-to-end API smoke test for the petstore reference server."""

from __future__ import annotations

from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from pathlib import Path

import aiosqlite
import pytest
from httpx import ASGITransport, AsyncClient

from server.app import build_app


@asynccontextmanager
async def _api_client(database_path: Path) -> AsyncIterator[tuple[AsyncClient, str]]:
    app = build_app(database_path=database_path)
    transport = ASGITransport(app=app)
    async with app.router.lifespan_context(app):
        category_id = app.state.seed_category_id
        async with AsyncClient(transport=transport, base_url="http://test") as client:
            yield client, category_id


@pytest.fixture
async def api_client(tmp_path: Path) -> AsyncIterator[tuple[AsyncClient, str]]:
    async with _api_client(tmp_path / "petstore.sqlite3") as client:
        yield client


@pytest.mark.asyncio
async def test_startup_migrates_legacy_ownerless_pets(tmp_path: Path) -> None:
    database_path = tmp_path / "petstore.sqlite3"
    async with _api_client(database_path) as (_, category_id), aiosqlite.connect(database_path) as db:
        await db.execute(
            """INSERT INTO owners (full_name, mailing_address)
               VALUES ('Alex', '{"street":"Main","city":"Boston","postal_code":"02108"}')"""
        )
        [(owner_id,)] = await db.execute_fetchall("SELECT id FROM owners")
        await db.executemany(
            """INSERT INTO pets (name, status, species, category_id, owner_id, tag_count, tags, featured_attribute)
               VALUES (?, 'available', 1, ?, ?, 1, '{"items":["friendly"]}', '{"name":"color","color":"golden"}')""",
            [("Comet", category_id, ""), ("Nova", category_id, owner_id)],
        )
        ids = {name: pet_id for name, pet_id in await db.execute_fetchall("SELECT name, id FROM pets")}
        await db.commit()

    for _ in range(2):
        async with _api_client(database_path) as (client, _category_id):
            for name, expected_owner in [("Comet", None), ("Nova", owner_id)]:
                response = await client.get(f"/pets/{ids[name]}")
                assert response.status_code == 200
                pet = response.json()["pet"]
                assert pet["name"] == name
                assert pet.get("owner_id") == expected_owner
        async with aiosqlite.connect(database_path) as db:
            rows = await db.execute_fetchall("SELECT name, owner_id FROM pets ORDER BY name")
            assert list(rows) == [("Comet", None), ("Nova", owner_id)]


@pytest.mark.asyncio
async def test_health_check(api_client: tuple[AsyncClient, str]) -> None:
    client, _category_id = api_client
    response = await client.get("/health")
    assert response.status_code == 200
    assert response.json()["status"] == "ok"


@pytest.mark.asyncio
async def test_pet_crud_lifecycle(api_client: tuple[AsyncClient, str]) -> None:
    client, category_id = api_client
    create_payload = {
        "name": "Comet",
        "status": "available",
        "species": 1,
        "category_id": category_id,
        "owner_id": None,
        "tag_count": 2,
        "tags": ["friendly", "trained"],
        "attributes": [
            {"name": "color", "value": {"color": "golden"}},
            {"name": "weight", "value": {"weight_kg": 12.5}},
        ],
        "metadata": {"notes": "demo pet"},
    }
    create_response = await client.post("/pets", json=create_payload)
    assert create_response.status_code == 201
    pet_id = create_response.json()["id"]
    assert pet_id

    get_response = await client.get(f"/pets/{pet_id}")
    assert get_response.status_code == 200
    pet = get_response.json()["pet"]
    assert pet["name"] == "Comet"
    assert pet["status"] == "available"
    assert pet["species"] == 1
    assert pet["category"]["id"] == category_id
    assert pet["store"]["name"] == "Demo Store"

    update_payload = dict(create_payload)
    update_payload["name"] = "Comet Updated"
    update_payload["status"] = "pending"
    update_response = await client.put(f"/pets/{pet_id}", json=update_payload)
    assert update_response.status_code == 200
    assert update_response.json()["updated"] is True

    delete_response = await client.delete(f"/pets/{pet_id}")
    assert delete_response.status_code == 204

    missing_response = await client.get(f"/pets/{pet_id}")
    assert missing_response.status_code == 404
