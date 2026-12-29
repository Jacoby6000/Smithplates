#!/usr/bin/env python3
"""Execute a language-neutral HTTP test case via the generated OpenAPI client."""

from __future__ import annotations

from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any

from http_case import StepResult, load_case, main
from petstore_client.api.default_api import DefaultApi
from petstore_client.api_client import ApiClient
from petstore_client.configuration import Configuration
from petstore_client.exceptions import ApiException
from petstore_client.models.create_pet_request_content import CreatePetRequestContent
from petstore_client.models.place_order_request_content import PlaceOrderRequestContent
from petstore_client.models.update_pet_body import UpdatePetBody


def model_to_json(value: Any) -> dict[str, Any] | None:
    if value is None:
        return None
    if hasattr(value, "to_dict"):
        converted = value.to_dict()
        if isinstance(converted, dict):
            return converted
        raise TypeError(f"{type(value).__name__}.to_dict() returned {type(converted).__name__}, expected dict")
    if isinstance(value, dict):
        return value
    raise TypeError(f"unsupported response payload type: {type(value).__name__}")


def step_result_from_api_response(response: Any) -> StepResult:
    headers = dict(response.headers or {})
    return StepResult(
        status_code=response.status_code,
        headers=headers,
        response_json=model_to_json(response.data),
        response_body=response.raw_data.decode("utf-8") if response.raw_data else None,
    )


def step_result_from_api_exception(error: ApiException) -> StepResult:
    headers = dict(error.headers or {})
    response_json = model_to_json(error.data) if error.data is not None else None
    return StepResult(
        status_code=error.status or 0,
        headers=headers,
        response_json=response_json,
        response_body=error.body,
    )


def require_path_param(path_params: dict[str, Any], key: str, operation_id: str) -> str:
    value = path_params.get(key)
    if value is None:
        raise ValueError(f"{operation_id}: missing required path parameter '{key}'")
    return str(value)


def deserialize_body(model_cls: Any, json_body: Any, operation_id: str) -> Any:
    if json_body is None:
        raise ValueError(f"{operation_id}: request.json body is required")
    model = model_cls.from_dict(json_body)
    if model is None:
        raise ValueError(f"{operation_id}: request.json did not deserialize into {model_cls.__name__}")
    return model


OperationHandler = Callable[[DefaultApi, dict[str, Any], Any], Awaitable[Any]]


async def _health_check(api: DefaultApi, _path_params: dict[str, Any], _json_body: Any) -> Any:
    return await api.health_check_with_http_info()


async def _create_pet(api: DefaultApi, _path_params: dict[str, Any], json_body: Any) -> Any:
    body = deserialize_body(CreatePetRequestContent, json_body, "CreatePet")
    return await api.create_pet_with_http_info(create_pet_request_content=body)


async def _get_pet(api: DefaultApi, path_params: dict[str, Any], _json_body: Any) -> Any:
    pet_id = require_path_param(path_params, "petId", "GetPet")
    return await api.get_pet_with_http_info(pet_id=pet_id)


async def _update_pet(api: DefaultApi, path_params: dict[str, Any], json_body: Any) -> Any:
    pet_id = require_path_param(path_params, "petId", "UpdatePet")
    body = deserialize_body(UpdatePetBody, json_body, "UpdatePet")
    return await api.update_pet_with_http_info(pet_id=pet_id, update_pet_body=body)


async def _delete_pet(api: DefaultApi, path_params: dict[str, Any], _json_body: Any) -> Any:
    pet_id = require_path_param(path_params, "petId", "DeletePet")
    return await api.delete_pet_with_http_info(pet_id=pet_id)


async def _get_category(api: DefaultApi, path_params: dict[str, Any], _json_body: Any) -> Any:
    category_id = require_path_param(path_params, "categoryId", "GetCategory")
    return await api.get_category_with_http_info(category_id=category_id)


async def _place_order(api: DefaultApi, _path_params: dict[str, Any], json_body: Any) -> Any:
    body = deserialize_body(PlaceOrderRequestContent, json_body, "PlaceOrder")
    return await api.place_order_with_http_info(place_order_request_content=body)


async def _get_order(api: DefaultApi, path_params: dict[str, Any], _json_body: Any) -> Any:
    order_id = require_path_param(path_params, "orderId", "GetOrder")
    return await api.get_order_with_http_info(order_id=order_id)


OPERATION_HANDLERS: dict[str, OperationHandler] = {
    "HealthCheck": _health_check,
    "CreatePet": _create_pet,
    "GetPet": _get_pet,
    "UpdatePet": _update_pet,
    "DeletePet": _delete_pet,
    "GetCategory": _get_category,
    "PlaceOrder": _place_order,
    "GetOrder": _get_order,
}


async def execute_request(api: DefaultApi, request_spec: dict[str, Any]) -> StepResult:
    operation_id = request_spec["operationId"]
    handler = OPERATION_HANDLERS.get(operation_id)
    if handler is None:
        known = ", ".join(sorted(OPERATION_HANDLERS))
        raise ValueError(f"unsupported operationId '{operation_id}' (known: {known})")

    path_params = request_spec.get("pathParameters") or {}
    json_body = request_spec.get("json")
    try:
        response = await handler(api, path_params, json_body)
    except ApiException as error:
        return step_result_from_api_exception(error)
    return step_result_from_api_response(response)


async def run_case(case_file: Path, context_file: Path) -> None:
    case = load_case(case_file, context_file)
    configuration = Configuration(host=case.base_url, ignore_operation_servers=True)
    async with ApiClient(configuration=configuration) as api_client:
        api = DefaultApi(api_client)
        await case.run_steps(lambda request: execute_request(api, request))


if __name__ == "__main__":
    raise SystemExit(main(__doc__, run_case, ApiException))
