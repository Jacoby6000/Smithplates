"""Exercise the candidate server's HTTP string and SQL UUID boundaries."""

from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from pathlib import Path
from uuid import UUID

import aiosqlite
import pytest
from httpx import ASGITransport, AsyncClient
from server.app import build_app
from server.database import repository_lifespan


@asynccontextmanager
async def client_for(database: Path) -> AsyncIterator[tuple[AsyncClient, str]]:
    app = build_app(database_path=database)
    async with (
        app.router.lifespan_context(app),
        AsyncClient(transport=ASGITransport(app=app), base_url="http://test") as client,
    ):
        yield client, app.state.seed_category_id


def pet_body(category_id: str, owner_id: str | None = None) -> dict[str, object]:
    return {
        "name": "Comet",
        "status": "available",
        "species": 1,
        "category_id": category_id,
        "owner_id": owner_id,
        "tag_count": 1,
        "tags": ["friendly"],
        "attributes": [{"name": "color", "value": {"color": "golden"}}],
    }


async def test_pet_references(tmp_path: Path) -> None:
    database = tmp_path / "pets.db"
    async with client_for(database) as (client, category_id), aiosqlite.connect(database) as db:
        assert str(UUID(category_id)) == category_id
        category = (await client.get(f"/categories/{category_id}")).json()["category"]
        assert category["id"] == category_id
        assert category["store_id"] == category["store"]["id"] == str(UUID(category["store_id"]))
        await db.execute(
            """INSERT INTO owners (full_name, mailing_address)
               VALUES ('Alex', '{"street":"Main","city":"Boston","postal_code":"02108"}')"""
        )
        [(owner_id,)] = await db.execute_fetchall("SELECT id FROM owners")
        await db.commit()
        created = await client.post("/pets", json=pet_body(category_id, owner_id))
        assert created.status_code == 201
        pet_id = created.json()["id"]
        assert str(UUID(pet_id)) == pet_id
        pet = (await client.get(f"/pets/{pet_id}")).json()["pet"]
        assert pet["id"] == pet_id
        assert pet["category_id"] == pet["category"]["id"] == category_id
        assert pet["owner_id"] == pet["owner"]["id"] == owner_id
        assert pet["store"]["id"] == pet["category"]["store_id"] == category["store_id"]
        updated = await client.put(f"/pets/{pet_id}", json=pet_body(category_id))
        assert updated.status_code == 200
        assert await db.execute_fetchall("SELECT owner_id FROM pets") == [(None,)]
        await db.execute("UPDATE pets SET owner_id = ''")
        await db.commit()

    # The old server used an empty string for a missing owner.
    async with client_for(database) as (client, _), aiosqlite.connect(database) as db:
        assert await db.execute_fetchall("SELECT owner_id FROM pets") == [(None,)]
        pet = (await client.get(f"/pets/{pet_id}")).json()["pet"]
        assert pet.get("owner_id") is None and pet.get("owner") is None

    async with repository_lifespan(database) as repositories:
        record = await repositories.pets.get_pet_record(id=UUID(pet_id))
        assert record is not None and record.id == UUID(pet_id)
        assert record.category_id == UUID(category_id) and record.owner_id is None
        with pytest.raises(TypeError, match=r"expected uuid\.UUID"):
            await repositories.pets.get_pet_record(id=pet_id)


async def test_order_references(tmp_path: Path) -> None:
    database = tmp_path / "orders.db"
    async with client_for(database) as (client, _), aiosqlite.connect(database) as db:
        created = await client.post("/orders", json={"label": "demo", "status": "placed", "priority": 1})
        assert created.status_code == 201
        order_id = created.json()["id"]
        assert str(UUID(order_id)) == order_id
        await db.execute(
            """INSERT INTO order_lines (order_id, pet_id, quantity, unit_price_cents, fulfillment)
               VALUES (?, 'seed-pet', 1, 1999, '{"pending":"awaiting-stock"}')""",
            (order_id,),
        )
        await db.commit()
        order = (await client.get(f"/orders/{order_id}")).json()["order"]
        assert order["id"] == order["lines"][0]["order_id"] == order_id
        assert order["lines"][0]["pet_id"] == "seed-pet"


async def test_malformed_ids(tmp_path: Path) -> None:
    async with client_for(tmp_path / "invalid.db") as (client, category_id):
        for resource in ("pets", "categories", "orders"):
            assert (await client.get(f"/{resource}/bad-id")).status_code == 404
        body = pet_body(category_id)
        assert (await client.put("/pets/bad-id", json=body)).status_code == 404
        assert (await client.delete("/pets/bad-id")).status_code == 404
        created = await client.post("/pets", json=body)
        path = f"/pets/{created.json()['id']}"
        for invalid in (pet_body("bad-id"), pet_body(category_id, "bad-id"), pet_body(category_id, "")):
            for response in (await client.post("/pets", json=invalid), await client.put(path, json=invalid)):
                assert response.status_code == 422
                assert response.json()["detail"] == "Expected a UUID reference"
