import subprocess
import sys
from decimal import Decimal
from typing import get_type_hints
from unittest.mock import ANY, AsyncMock

import httpx
import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient
from generated.example._input_package_details import _InputPackageDetails
from generated.example.base_model import BaseModel
from generated.example.choose_item_input import ChooseItemInput
from generated.example.condition import Condition
from generated.example.item_details import ItemDetails, _SmithplatesRequest
from generated.example.package_details import PackageDetails
from generated.example.priority import Priority
from generated.example.selection import SelectionReceipt
from generated.example.selection_details import SelectionDetails
from generated.example.selection_level import SelectionLevel
from generated.example.selection_level_shape import SelectionLevelShape
from generated.example.send_package_input import SendPackageInput
from generated.example.set_priority_input import SetPriorityInput
from generated.example.shelf_item_output import ShelfItemOutput
from generated.example.shelf_sku_output import ShelfSkuOutput
from generated.example.type_adapter import TypeAdapter
from generated.example.warehouse_api.api_exception_handler import DefaultFallbackApiExceptionHandler
from generated.example.warehouse_api.app_factory import (
    configure_fallback_exception_handlers,
    configure_services,
    create_app,
)
from generated.example.warehouse_api.app_services import ApiServices
from generated.example.warehouse_api.client.warehouse_client import WarehouseApiClient
from generated.example.warehouse_api.model_validation import validate_api_model
from generated.smithplates.codegen.http.bindings import ResponseVariantBinding, responses
from pydantic import ValidationError


def item(**changes: object) -> ItemDetails:
    return _SmithplatesRequest.model_validate(
        {
            "name": "Box",
            "package": {"weightKg": 0.1, "dimensions": {"lengthCm": 4, "widthCm": 3, "heightCm": 2}},
            **changes,
        }
    )


def test_defaults_apply_only_to_missing_fields() -> None:
    details = item()
    assert details.quantity == 1
    assert details.fragile is False
    assert details.note == 'Store "upright"\r\nKeep dry'
    assert details.price == Decimal("0.01")
    assert details.labels is None
    assert item(quantity=100, labels=["a", "b", "c"], rating=5, fragile=True).fragile is True
    assert item(rating=None).rating is None


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("name", ""),
        ("name", "x" * 33),
        ("quantity", 0),
        ("quantity", 101),
        ("quantity", None),
        ("fragile", None),
        ("labels", []),
        ("labels", ["a", "b", "c", "d"]),
        ("rating", 6),
        ("labels", ["a", "a"]),
        ("labels", ["A"]),
        ("attributes", {"a": 1, "b": 2}),
        ("attributes", {"A": 1}),
        ("attributes", {"a": 0}),
        ("sets", [{"a": 1, "b": 2}, {"b": 2, "a": 1}]),
        ("sets", [{"a": 101}]),
        ("condition", "broken"),
        ("quantity", "2"),
        ("fragile", "false"),
        ("extra", 1),
        ("price", Decimal("0.00999999999999999999")),
    ],
)
def test_invalid_member_and_target_values(field: str, value: object) -> None:
    with pytest.raises(ValidationError) as error:
        item(**{field: value})
    assert error.value.errors()[0]["loc"][0] == field


def test_nested_fractional_minimum() -> None:
    package = item().package.model_dump()
    with pytest.raises(ValidationError) as error:
        item(package={**package, "weightKg": 0.09})
    assert error.value.errors()[0]["loc"] == ("package", "weightKg")
    with pytest.raises(ValidationError) as error:
        item(package={**package, "weights": [Decimal("0.00999999999999999999")]})
    assert error.value.errors()[0]["loc"] == ("package", "weights", 0)


def test_order_and_independent_collection_defaults() -> None:
    first = item(labels=["z", "a"], condition="new")
    assert first.labels == ["z", "a"]
    first.attributes["a"] = 2
    first.sets.append({"b": 3})
    assert item().attributes == {}
    assert item().sets == []


def test_returning_request_uses_shared_response_binding() -> None:
    variant = ResponseVariantBinding("ItemDetails", 200, "application/json")
    assert responses(variant).variant_for(item()) is variant


def test_mixed_bindings_validate_the_payload_as_one_object() -> None:
    app = FastAPI()
    service = AsyncMock()
    output = ShelfSkuOutput(shelfId="1", sku="sku")
    service.update_shelf.return_value = output
    configure_services(app, ApiServices(warehouse_api=service))
    client = TestClient(app)
    for invalid in ({"unknown": 1}, {"shelfId": "2"}, {"itemCount": None}, {"itemCount": "2"}, {"itemCount": 0}):
        assert client.post("/shelves/1", json={"text": "hi", **invalid}).status_code == 422
    service.update_shelf.assert_not_awaited()
    assert client.post("/shelves/1", json={"text": "hi"}).status_code == 200
    service.update_shelf.assert_awaited_once_with(shelf_id="1", text="hi", item_count=5)
    assert client.post("/shelves/1", json={"text": "hi", "itemCount": 2}).status_code == 200
    assert service.update_shelf.await_args.kwargs["item_count"] == 2


@pytest.mark.asyncio
async def test_mixed_framework_names_preserve_model_types() -> None:
    hints = get_type_hints(WarehouseApiClient.put_items)
    assert hints["items"] == BaseModel | None
    assert hints["adapter"] == TypeAdapter | None
    assert hints["price"] == Decimal | None
    app = FastAPI()
    service = AsyncMock()
    output = ShelfSkuOutput(shelfId="1", sku="sku")
    service.put_items.return_value = output
    configure_services(app, ApiServices(warehouse_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://testserver") as transport:
        assert (await transport.post("/items/1")).status_code == 200
        assert service.put_items.await_args.kwargs["price"] == Decimal("1.25")
        assert (await transport.post("/items/1", json={"items": {"count": "1"}})).status_code == 422
        client = WarehouseApiClient(transport, "http://testserver")
        assert await client.put_items(1, BaseModel(count=1), TypeAdapter(count=2), None, None, None, None) == output
        args = service.put_items.await_args.kwargs
        assert isinstance(args["items"], BaseModel) and args["items"].count == 1
        assert isinstance(args["adapter"], TypeAdapter) and args["adapter"].count == 2


@pytest.mark.asyncio
@pytest.mark.parametrize("value", [None, "abc"])
async def test_mixed_wire_names_and_dispatch_helpers(value: str | None) -> None:
    app = FastAPI()
    service = AsyncMock()
    output = ShelfSkuOutput(shelfId="1", sku="sku")
    service.send_package.return_value = output
    configure_services(app, ApiServices(warehouse_api=service))
    body = {"from": "origin", "_token": "key", "_bodyAdapter": "raw", "field_from": "other"}
    shared = SendPackageInput.model_validate({"room": 1, **body})
    assert shared.model_dump(exclude_none=True, by_alias=True) == {"room": 1, **body}
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app)) as transport:
        client = WarehouseApiClient(transport, "http://testserver")
        assert await client.send_package(1, value, "mode", "json", "origin", "key", "raw", "other") == output
    service.send_package.assert_awaited_once_with(
        room=1,
        cast=value,
        _cast="mode",
        _body="json",
        from_="origin",
        _token="key",
        _body_adapter="raw",
        field_from="other",
    )


@pytest.mark.asyncio
async def test_generated_client_body_defaults_and_typed_parameters() -> None:
    app = FastAPI()
    service = AsyncMock()
    output = ShelfSkuOutput(shelfId="1", sku="sku")
    service.update_shelf.return_value = output
    service.set_count.return_value = output
    service.set_priority.return_value = output
    service.slot_packages.return_value = output
    service.record_package.return_value = output
    configure_services(app, ApiServices(warehouse_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app)) as transport:
        client = WarehouseApiClient(transport, "http://testserver")
        assert await client.update_shelf("1", "hi", None) == output
        service.update_shelf.assert_awaited_once_with(shelf_id="1", text="hi", item_count=5)
        assert await client.set_count(room=7, size=2**34, condition=Condition.NEW, count=0) == output
        service.set_count.assert_awaited_once_with(room=7, size=2**34, condition=Condition.NEW, count=0)
        assert service.set_count.await_args.kwargs["condition"] is Condition.NEW
        assert await client.set_priority(7, None) == output
        assert await client.set_priority(7, Priority.HIGH) == output
        default, explicit = service.set_priority.await_args_list
        assert default.kwargs["priority"] is Priority.LOW
        assert explicit.kwargs["priority"] is Priority.HIGH
        details = SelectionDetails(rating=1)
        assert await client.record_package(7, None, details, None, None) == output
        service.record_package.assert_awaited_once_with(
            room=7, price=Decimal("1.25"), details=ANY, count=5, active=True
        )
        assert service.record_package.await_args.kwargs["details"].rating == 1
        assert await client.record_package(7, Decimal("2.5"), None, 0, False) == output
        service.record_package.assert_awaited_with(room=7, price=Decimal("2.5"), details=None, count=0, active=False)
        package = item().package
        assert await client.slot_packages(7, [1, 2], [None, package]) == output
        assert service.slot_packages.await_args.kwargs["sizes"] == [1, 2]
        empty, filled = service.slot_packages.await_args.kwargs["slots"]
        assert empty is None
        assert filled.weightKg == package.weightKg


@pytest.fixture
def warehouse() -> tuple[TestClient, AsyncMock]:
    app = FastAPI()
    service = AsyncMock()
    for method in (
        "assign_shelf_sku",
        "choose_item",
        "record_package",
        "reject_null_body",
        "set_count",
        "set_priority",
        "store_packages",
        "slot_packages",
        "name_packages",
        "sort_packages",
        "inspect_package",
        "require_package",
    ):
        getattr(service, method).return_value = ShelfSkuOutput(shelfId="1", sku="sku")
    configure_services(app, ApiServices(warehouse_api=service))
    return TestClient(app), service


def test_string_payload_accepts_text_and_json_strings(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    url = "/shelves/1/skus"
    headers = {"content-type": "text/plain"}
    assert client.post(url, content=b"x", headers=headers).status_code == 422
    for invalid in ("x", 123, True):
        assert client.post(url, json=invalid).status_code == 422
    service.assign_shelf_sku.assert_not_awaited()
    assert client.post(url, content=b"sku", headers=headers).status_code == 201
    assert client.post(url, json="abc").status_code == 201
    assert [call.kwargs["sku"] for call in service.assign_shelf_sku.await_args_list] == ["sku", "abc"]


def test_operation_names_do_not_replace_validation_helpers(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    assert client.post("/counts/7").status_code == 200
    assert client.post("/counts/7", content=b"null", headers={"content-type": "application/json"}).status_code == 422
    assert client.post("/counts/7", json=1).status_code == 200
    assert [call.kwargs["count"] for call in service.set_count.await_args_list] == [5, 1]
    service.reject_null_body.assert_not_awaited()
    assert client.post("/reject").status_code == 200
    service.reject_null_body.assert_awaited_once()


def test_explicit_null_uses_validation_handler() -> None:
    service = AsyncMock()
    handler = AsyncMock(wraps=DefaultFallbackApiExceptionHandler())
    client = TestClient(create_app(ApiServices(warehouse_api=service), handler))
    for body in (b"false", b"null"):
        response = client.post("/counts/7", content=body, headers={"content-type": "application/json"})
        assert response.status_code == 422
        assert response.headers["content-type"] == "application/problem+json"
        assert response.json()["title"] == "Request validation failed"
        handler.handle_validation_error.assert_awaited_once()
        assert handler.handle_validation_error.await_args.args[1].errors()[0]["loc"] == ("body",)
        handler.reset_mock()
    service.set_count.assert_not_awaited()


@pytest.mark.parametrize("url", ["/counts/7", "/choose"])
def test_headerless_json_null_is_not_omission(url: str) -> None:
    service = AsyncMock()
    service.set_count.return_value = service.choose_item.return_value = ShelfSkuOutput(shelfId="1", sku="sku")
    app = FastAPI(strict_content_type=False)
    configure_services(app, ApiServices(warehouse_api=service))
    configure_fallback_exception_handlers(app, DefaultFallbackApiExceptionHandler())
    client = TestClient(app)
    response = client.post(url, content=b"null")
    assert response.status_code == 422
    assert response.headers["content-type"] == "application/problem+json"
    assert response.json()["title"] == "Request validation failed"
    service.set_count.assert_not_awaited()
    service.choose_item.assert_not_awaited()
    assert client.post(url).status_code == 200


def test_empty_body_and_json_null_are_distinct(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for url in ("/counts/7", "/choose", "/sort/7", "/name/7", "/record/7", "/priority/7"):
        for content in (b"null", b"\xef\xbb\xbfnull", "null".encode("utf-16")):
            assert client.post(url, content=content, headers={"content-type": "application/json"}).status_code == 422
    assert client.post("/counts/7?size=0").status_code == 422
    assert client.post("/counts/7?condition=used").status_code == 422
    assert client.post("/counts/7", json="5").status_code == 422
    service.set_count.assert_not_awaited()
    service.choose_item.assert_not_awaited()
    service.sort_packages.assert_not_awaited()
    service.name_packages.assert_not_awaited()
    assert client.post("/name/7").status_code == 200
    service.name_packages.assert_awaited_once_with(room=7, named={})
    assert client.post("/sort/7").status_code == 200
    service.sort_packages.assert_awaited_once_with(room=7, packages=None, named=None, priority=None, receipt=None)
    assert client.post("/counts/7", content=b"").status_code == 200
    service.set_count.assert_awaited_once_with(room=7, size=2, condition=Condition.NEW, count=5)
    assert service.set_count.await_args.kwargs["condition"] is Condition.NEW


def test_required_with_default_allows_omission_only(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for url in ("/choose", "/record/7"):
        assert client.post(url, json={"count": None}).status_code == 422
    assert client.post("/record/7?price=0").status_code == 422
    service.record_package.assert_not_awaited()
    for response in (client.post("/record/7"), client.post("/record/7", json={})):
        assert response.status_code == 200
    assert service.record_package.await_count == 2
    for call in service.record_package.await_args_list:
        assert call.kwargs == dict(room=7, price=Decimal("1.25"), details=None, count=5, active=True)


def test_bound_priority(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for value in (True, "1", 1.0, 3):
        assert client.post("/priority/7", json=value).status_code == 422
        assert client.post("/sort/7", json={"priority": value}).status_code == 422
    service.set_priority.assert_not_awaited()
    service.sort_packages.assert_not_awaited()
    assert client.post("/priority/7").status_code == 200
    assert client.post("/priority/7", json=2).status_code == 200
    default, explicit = service.set_priority.await_args_list
    assert default.kwargs["priority"] is Priority.LOW
    assert explicit.kwargs["priority"] is Priority.HIGH


def test_path_default_is_model_only(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    assert SetPriorityInput.model_validate({}).room == 1
    assert get_type_hints(WarehouseApiClient.set_priority)["room"] is int
    assert client.post("/priority/7").status_code == 200
    service.set_priority.assert_awaited_once_with(room=7, priority=Priority.LOW)


def test_sparse_body_preserves_null_slots_and_validates_items(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    params = client.get("/openapi.json").json()["paths"]["/slots/{room}"]["post"]["parameters"]
    sizes = next(p["schema"] for p in params if p["name"] == "sizes")
    items = next(t["items"] for t in sizes["anyOf"] if t["type"] == "array")
    assert items["type"] == "integer"
    assert client.post("/slots/7?sizes=1&sizes=0").status_code == 422
    package = item().package.model_dump(mode="json")
    assert client.post("/slots/7", json=[None, {**package, "weightKg": 0}]).status_code == 422
    service.slot_packages.assert_not_awaited()
    assert client.post("/slots/7", json=[None, package]).status_code == 200
    empty, filled = service.slot_packages.await_args.kwargs["slots"]
    assert empty is None
    assert filled.weightKg == 0.1


@pytest.mark.asyncio
async def test_request_aliases_preserve_shared_models_and_wire_keys(warehouse: tuple[TestClient, AsyncMock]) -> None:
    server, service = warehouse
    receipt = {"code": "A", "from": "dock"}
    package = item().package.model_dump(mode="json")
    body = {"packages": [package], "receipt": receipt, "selection": {"receipt": receipt}}
    shared = ChooseItemInput.model_validate(body)
    assert isinstance(shared.receipt, _InputPackageDetails)
    assert isinstance(shared.selection, SelectionReceipt)
    assert isinstance(shared.selection.receipt, _InputPackageDetails)
    assert shared.packages and isinstance(shared.packages[0], PackageDetails)
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=server.app)) as transport:
        client = WarehouseApiClient(transport, "http://testserver")
        await client.choose_item(shared)
        await client.sort_packages(7, shared.packages, None, None, shared.receipt)
    parsed = service.choose_item.await_args.kwargs["choose_item_input"]
    assert parsed.receipt.field_from == parsed.selection.receipt.field_from == "dock"
    mixed = service.sort_packages.await_args.kwargs
    assert mixed["receipt"].field_from == "dock"
    assert isinstance(mixed["packages"][0], PackageDetails)
    assert server.post("/choose", json={"receipt": package}).status_code == 422
    assert server.post("/sort/7", json={"packages": [receipt]}).status_code == 422


def test_bound_collections(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    package = item().package.model_dump(mode="json")
    invalid = {**package, "weightKg": 0}
    for packages in ([], [package, package], [invalid]):
        assert client.post("/store/7", json=packages).status_code == 422
        assert client.post("/sort/7", json={"packages": packages}).status_code == 422
    assert client.post("/store/7").status_code == 422
    assert client.post("/sort/7", json={"named": {"a": invalid}}).status_code == 422
    assert client.post("/name/7", json={"a": invalid}).status_code == 422
    assert client.post("/name/7", json={"a": package}).status_code == 200
    assert service.name_packages.await_args.kwargs["named"]["a"].weightKg == 0.1
    service.store_packages.assert_not_awaited()
    service.sort_packages.assert_not_awaited()
    distinct = [package, {**package, "weightKg": 2}]
    assert client.post("/store/7", json=distinct).status_code == 200
    assert client.post("/sort/7", json={"packages": distinct, "named": {"a": package}}).status_code == 200
    assert service.store_packages.await_args.kwargs["packages"][1].weightKg == 2
    assert service.sort_packages.await_args.kwargs["named"]["a"].weightKg == 0.1


def test_nested_payload_presence(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for url in ("/inspect", "/require"):
        assert client.post(url, json={}).status_code == 422
    for content in (b"", b"null"):
        headers = {"content-type": "application/json"}
        assert client.post("/require", content=content, headers=headers).status_code == 422
        assert client.post("/inspect", content=content, headers=headers).status_code == 200
        assert service.inspect_package.await_args.kwargs["inspect_package_input"].field_from is None
    service.require_package.assert_not_awaited()


@pytest.mark.asyncio
async def test_nested_payload_aliases(warehouse: tuple[TestClient, AsyncMock]) -> None:
    server, service = warehouse
    package = item().package
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=server.app)) as transport:
        client = WarehouseApiClient(transport, "http://testserver")
        await client.inspect_package(from_=package)
        assert service.inspect_package.await_args.kwargs["inspect_package_input"].field_from.weightKg == 0.1
        await client.inspect_package()
        assert service.inspect_package.await_args.kwargs["inspect_package_input"].field_from is None
        await client.require_package(class_=package)
        assert service.require_package.await_args.kwargs["require_package_input"].field_class.weightKg == 0.1


def test_combined_client_import_without_fastapi() -> None:
    subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys; sys.modules['fastapi'] = None; "
            "from generated.example.warehouse_api.client.warehouse_client import WarehouseApiClient; "
            "from generated.example.choose_item_input import ChooseItemInput, _SmithplatesRequest; "
            "assert ChooseItemInput.model_validate({'condition': 'used'}).condition.value == 'used'; "
            "assert not _SmithplatesRequest.__pydantic_complete__",
        ],
        check=True,
    )


def test_recursive_request_schema(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    assert client.get("/openapi.json").status_code == 200
    details = {"rating": 1, "child": {"rating": 2, "children": [{"rating": 3}]}}
    assert client.post("/choose", json={"selection": {"details": details}}).status_code == 200
    parsed = service.choose_item.await_args.kwargs["choose_item_input"].selection.details
    assert parsed.child.children[0].rating == 3
    for nested in ({"child": {"rating": "2"}}, {"children": [{"rating": "3"}]}):
        body = {"selection": {"details": {"rating": 1, **nested}}}
        assert client.post("/choose", json=body).status_code == 422
    service.choose_item.assert_awaited_once()


def test_union_variants_preserve_colliding_target_types(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for value, status in (("1", 422), (1, 200)):
        for selection in ({"details": {"rating": value}}, {"level": value}):
            assert client.post("/choose", json={"selection": selection}).status_code == status
    details, level = service.choose_item.await_args_list
    assert isinstance(details.kwargs["choose_item_input"].selection.details, SelectionDetails)
    assert level.kwargs["choose_item_input"].selection.level is SelectionLevel.OK
    assert client.post("/choose", json={"selection": {"level": {"x": 1}}}).status_code == 422
    assert client.post("/choose", json={"selection": {"other": {"x": 1}}}).status_code == 200
    assert isinstance(service.choose_item.await_args.kwargs["choose_item_input"].selection.other, SelectionLevelShape)
    with pytest.raises(ValidationError):
        ChooseItemInput.model_validate({"selection": {"level": {"x": 1}}})
    assert ChooseItemInput.model_validate({"selection": {"level": "1"}}).selection is not None


def test_nested_collections_validate_structure_and_union_children(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    package = item().package.model_dump(mode="json")
    for weight, status in ((0, 422), (0.1, 200)):
        child = {**package, "weightKg": weight}
        for body in (
            {"packages": [child]},
            {"byName": {"a": child}},
            {"selection": {"ordered": [child]}},
            {"selection": {"named": {"a": child}}},
        ):
            assert client.post("/choose", json=body).status_code == status
    assert service.choose_item.await_count == 4


def test_defaultable_documents_and_strict_int_enums(warehouse: tuple[TestClient, AsyncMock]) -> None:
    client, service = warehouse
    for invalid in (True, "1", 1.0, 3, None):
        assert client.post("/choose", json={"priority": invalid}).status_code == 422
        assert client.post("/choose", json={"priorities": [invalid]}).status_code == 422
    assert client.post("/choose", json={"condition": None}).status_code == 422
    assert client.post("/choose", json={"condition": "used"}).status_code == 422
    assert ChooseItemInput.model_validate({"condition": "used"}).condition is Condition.USED
    service.choose_item.assert_not_awaited()
    for response in (
        client.post("/choose"),
        client.post("/choose", json={}),
        client.post("/choose", json={"condition": "new"}),
    ):
        assert response.status_code == 200
    for call in service.choose_item.await_args_list:
        model = call.kwargs["choose_item_input"]
        assert isinstance(model, ChooseItemInput)
        assert model.count == 5
        assert model.priority is Priority.LOW
        assert model.condition is Condition.NEW
    assert client.post("/choose", json={"priority": 2, "priorities": [1]}).status_code == 200
    assert service.choose_item.await_args.kwargs["choose_item_input"].priority is Priority.HIGH
    assert ChooseItemInput.model_validate({"priority": "1"}).priority is Priority.LOW


@pytest.mark.asyncio
async def test_aliased_response_headers_round_trip() -> None:
    app = FastAPI()
    service = AsyncMock()
    body = {"itemId": "1", "name": "box", "field__token": "body"}
    output = ShelfItemOutput.model_validate({**body, "_token": "abc", "class": "A"})
    service.create_shelf_item.return_value = output
    configure_services(app, ApiServices(warehouse_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test") as transport:
        response = await transport.post("/warehouses/w-7/shelves/1/items", json=item().model_dump(mode="json"))
        assert response.status_code == 201
        assert response.headers["X-Token"] == "abc"
        assert response.headers["X-Class"] == "A"
        assert response.json() == body
        client = WarehouseApiClient(transport, "http://test")
        assert await client.create_shelf_item(None, "w-7", "1", None, None, item()) == output


def test_http_validation_is_request_only() -> None:
    app = FastAPI()
    service = AsyncMock()
    configure_services(app, ApiServices(warehouse_api=service))
    client = TestClient(app)
    url = "/warehouses/w-7/shelves/1/items"
    body = item().model_dump(mode="json")
    output = ShelfItemOutput.model_validate({"itemId": "1", "name": "box", "details": {**body, "quantity": 101}})
    service.create_shelf_item.return_value = output
    assert client.post(url, json={}).status_code == 422
    assert client.post(url, json={**body, "extra": True}).status_code == 422
    assert client.post(url, json={**body, "package": {**body["package"], "extra": 1}}).status_code == 422
    assert client.post(url.replace("w-7", "bad"), json=body).status_code == 422
    assert client.post(url + "?limit=11", json=body).status_code == 422
    assert client.post(url + "?tag=abc&tag=abc", json=body).status_code == 422
    assert client.post(url + "?tag=ABC", json=body).status_code == 422
    assert client.post(url, headers={"X-Idempotency-Key": "x"}, json=body).status_code == 422
    service.create_shelf_item.assert_not_awaited()
    response = client.post(url, json=body)
    assert response.status_code == 201
    assert response.json()["details"]["quantity"] == 101
    parsed = validate_api_model(ShelfItemOutput, response.json())
    assert isinstance(parsed, ShelfItemOutput)
    assert parsed.details is not None and parsed.details.quantity == 101
    assert service.create_shelf_item.await_args.kwargs["limit"] == 5
    assert client.post(url + "?limit=10", json=body).status_code == 201
    assert service.create_shelf_item.await_args.kwargs["limit"] == 10
