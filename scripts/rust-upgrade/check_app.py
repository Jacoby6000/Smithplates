"""Run inside each generated Petstore tree using the example's pytest configuration."""

import os
from pathlib import Path

import httpx

from generated.petstore.api.petstore import apis
from generated.petstore.api.petstore.client.client_registry import create_api_clients
from server.app import build_app


def test_routes_package():
    assert (
        Path(apis.__file__).resolve() == Path.cwd() / "src/generated/petstore/api/petstore/apis/__init__.py"
    )
    if os.environ["PETSTORE_GENERATOR"] == "candidate":
        assert apis.__doc__ == "Routes for petstore.api#Petstore."
        assert apis.OPERATIONS == {
            "CreatePet": "create_pet",
            "DeletePet": "delete_pet",
            "GetCategory": "get_category",
            "GetOrder": "get_order",
            "GetPet": "get_pet",
            "HealthCheck": "health_check",
            "PetEvents": "pet_events",
            "PlaceOrder": "place_order",
            "ResolvePetLocation": "resolve_pet_location",
            "UpdatePet": "update_pet",
        }
    else:
        assert apis.__doc__ == "Generated HTTP route modules for Petstore."
        assert not hasattr(apis, "OPERATIONS")


async def test_generated_client(tmp_path):
    app = build_app(database_path=tmp_path / "petstore.sqlite3")
    async with app.router.lifespan_context(app):
        async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app)) as http:
            clients = create_api_clients(http, base_url="http://test")
            assert (await clients.health_client.health_check()).status == "ok"
