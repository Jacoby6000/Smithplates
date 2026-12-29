#!/usr/bin/env python3
"""Execute a language-neutral HTTP test case via the generated Smithplates httpx client."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import httpx
from generated.petstore.api.petstore.client.client_response import parse_client_response
from generated.petstore.api.petstore.client.operation_bindings import (
    OPERATION_HTTP_BINDINGS,
    ClientOperationHttpBinding,
)
from http_case import StepResult, load_case, main, raw_result


def model_to_json(value: Any) -> dict[str, Any] | None:
    if value is None:
        return None
    if hasattr(value, "model_dump"):
        dumped = value.model_dump(mode="json", exclude_none=True)
        if isinstance(dumped, dict):
            return dumped
        raise TypeError(f"{type(value).__name__}.model_dump() returned {type(dumped).__name__}, expected dict")
    if isinstance(value, dict):
        return value
    raise TypeError(f"unsupported response payload type: {type(value).__name__}")


def operation_binding(operation_id: str) -> ClientOperationHttpBinding:
    binding = OPERATION_HTTP_BINDINGS.get(operation_id)
    if binding is None:
        known = ", ".join(sorted(key for key in OPERATION_HTTP_BINDINGS if key[0].isupper()))
        raise ValueError(f"unsupported operationId '{operation_id}' (known: {known})")
    return binding


async def execute_client_request(
    client: httpx.AsyncClient,
    base_url: str,
    request_spec: dict[str, Any],
) -> StepResult:
    response = await client.request(
        request_spec["method"], f"{base_url}{request_spec['path']}", json=request_spec.get("json")
    )
    binding = operation_binding(request_spec["operationId"])
    try:
        model = parse_client_response(response, binding)
        response_json = model_to_json(model)
    except (httpx.HTTPStatusError, KeyError):
        return raw_result(response)

    return StepResult(
        status_code=response.status_code,
        headers=dict(response.headers),
        response_json=response_json,
        response_body=response.text or None,
    )


async def run_case(case_file: Path, context_file: Path) -> None:
    case = load_case(case_file, context_file)
    async with httpx.AsyncClient(follow_redirects=False) as client:
        await case.run_steps(lambda request: execute_client_request(client, case.base_url, request))


if __name__ == "__main__":
    raise SystemExit(main(__doc__, run_case, httpx.HTTPError))
