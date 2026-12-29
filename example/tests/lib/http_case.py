"""Read and run Petstore HTTP cases with a Python client adapter."""

from __future__ import annotations

import argparse
import asyncio
import json
import re
import sys
from collections.abc import Awaitable, Callable, Coroutine
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import httpx

VARIABLE_PATTERN = re.compile(r"\$\{([a-zA-Z_][a-zA-Z0-9_]*)\}")
SERVER_VARIABLE_PATTERN = re.compile(r"^\$\{server\.([a-zA-Z_][a-zA-Z0-9_]*)\}$")


def load_json(path: Path) -> dict[str, Any]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"expected a JSON object in {path}")
    return data


def merge_variables(
    case_variables: dict[str, Any] | None,
    server_variables: dict[str, Any],
) -> dict[str, Any]:
    merged = dict(server_variables)
    for key, raw_value in (case_variables or {}).items():
        if isinstance(raw_value, str):
            server_match = SERVER_VARIABLE_PATTERN.match(raw_value)
            if server_match is not None:
                server_key = server_match.group(1)
                if server_key not in server_variables:
                    raise ValueError(f"server variable '{server_key}' is not available")
                merged[key] = server_variables[server_key]
                continue
        merged[key] = raw_value
    return merged


def substitute_value(value: Any, variables: dict[str, Any]) -> Any:
    if isinstance(value, str):

        def replace(match: re.Match[str]) -> str:
            name = match.group(1)
            if name not in variables:
                raise ValueError(f"unknown variable '{name}'")
            return str(variables[name])

        return VARIABLE_PATTERN.sub(replace, value)
    if isinstance(value, list):
        return [substitute_value(item, variables) for item in value]
    if isinstance(value, dict):
        return {key: substitute_value(item, variables) for key, item in value.items()}
    return value


def json_pointer_get(document: Any, pointer: str) -> Any:
    if not pointer.startswith("$."):
        raise ValueError(f"unsupported capture pointer '{pointer}' (expected '$.…')")
    current: Any = document
    for segment in pointer[2:].split("."):
        if not isinstance(current, dict):
            raise ValueError(f"capture pointer '{pointer}' did not resolve to an object")
        if segment not in current:
            raise ValueError(f"capture pointer '{pointer}' missing segment '{segment}'")
        current = current[segment]
    return current


def matches_expected(actual: Any, expected: Any, path: str) -> None:
    if isinstance(expected, dict):
        if "$type" in expected or "$exists" in expected or "$minLength" in expected:
            if expected.get("$exists") is True:
                return
            expected_type = expected.get("$type")
            if expected_type == "string":
                if not isinstance(actual, str):
                    raise AssertionError(f"{path}: expected string, got {type(actual).__name__}")
                min_length = expected.get("$minLength")
                if isinstance(min_length, int) and len(actual) < min_length:
                    raise AssertionError(f"{path}: expected minLength {min_length}, got {len(actual)}")
                return
            if expected_type == "integer":
                if not isinstance(actual, int) or isinstance(actual, bool):
                    raise AssertionError(f"{path}: expected integer, got {actual!r}")
                return
            if expected_type == "boolean":
                if not isinstance(actual, bool):
                    raise AssertionError(f"{path}: expected boolean, got {actual!r}")
                return
            raise AssertionError(f"{path}: unsupported matcher {expected!r}")
        if isinstance(actual, dict):
            for key, expected_value in expected.items():
                if key not in actual:
                    raise AssertionError(f"{path}.{key}: missing key in response")
                matches_expected(actual[key], expected_value, f"{path}.{key}")
            return
        raise AssertionError(f"{path}: expected object, got {type(actual).__name__}")
    if isinstance(expected, list):
        if not isinstance(actual, list):
            raise AssertionError(f"{path}: expected array, got {type(actual).__name__}")
        if len(actual) != len(expected):
            raise AssertionError(f"{path}: expected array length {len(expected)}, got {len(actual)}")
        for index, expected_item in enumerate(expected):
            matches_expected(actual[index], expected_item, f"{path}[{index}]")
        return
    if actual != expected:
        raise AssertionError(f"{path}: expected {expected!r}, got {actual!r}")


@dataclass(frozen=True)
class StepResult:
    status_code: int
    headers: dict[str, str]
    response_json: dict[str, Any] | None
    response_body: str | None


def raw_result(response: httpx.Response) -> StepResult:
    try:
        parsed = response.json() if response.content else None
    except json.JSONDecodeError:
        parsed = None
    return StepResult(
        status_code=response.status_code,
        headers=dict(response.headers),
        response_json=parsed if isinstance(parsed, dict) else None,
        response_body=response.text or None,
    )


async def execute_raw_request(base_url: str, request: dict[str, Any]) -> StepResult:
    async with httpx.AsyncClient(follow_redirects=False) as client:
        response = await client.request(
            request["method"],
            f"{base_url}{request['path']}",
            headers=request.get("headers") or {},
            json=request.get("json"),
        )
    return raw_result(response)


def header_value(headers: dict[str, str], name: str) -> str | None:
    name_lower = name.lower()
    for key, value in headers.items():
        if key.lower() == name_lower:
            return value
    return None


def assert_step_expectations(
    step_id: str,
    expect_spec: dict[str, Any],
    result: StepResult,
    variables: dict[str, Any],
) -> None:
    expected_status = substitute_value(expect_spec["status"], variables)
    if result.status_code != expected_status:
        detail = result.response_body or result.response_json
        raise AssertionError(f"{step_id}: expected status {expected_status}, got {result.status_code}: {detail}")

    expected_headers = substitute_value(expect_spec.get("headers") or {}, variables)
    for header_name, expected_value in expected_headers.items():
        actual_value = header_value(result.headers, header_name)
        if actual_value != expected_value:
            raise AssertionError(f"{step_id}: header {header_name}: expected {expected_value!r}, got {actual_value!r}")

    if "json" in expect_spec:
        if result.response_json is None:
            raise AssertionError(f"{step_id}: expected JSON response body, got none")
        expected_json = substitute_value(expect_spec["json"], variables)
        matches_expected(result.response_json, expected_json, f"{step_id}.json")

    if "body" in expect_spec:
        expected_body = substitute_value(expect_spec["body"], variables)
        if result.response_body != expected_body:
            raise AssertionError(f"{step_id}: body expected {expected_body!r}, got {result.response_body!r}")


@dataclass(frozen=True)
class Case:
    base_url: str
    steps: list[dict[str, Any]]
    variables: dict[str, Any]

    async def run_steps(self, send: Callable[[dict[str, Any]], Awaitable[StepResult]]) -> None:
        variables = self.variables.copy()
        for index, step in enumerate(self.steps, start=1):
            step_id = step.get("id") or f"step-{index}"
            request = substitute_value(step["request"], variables)
            transport = request.get("transport", "client")
            if transport == "raw":
                result = await execute_raw_request(self.base_url, request)
            elif transport == "client":
                if not request.get("operationId"):
                    method, path = request.get("method"), request.get("path")
                    raise ValueError(f"request for {method} {path} is missing operationId")
                result = await send(request)
            else:
                raise ValueError(f"{step_id}: unsupported request transport '{transport}'")

            for name, pointer in (step.get("capture") or {}).items():
                if result.response_json is None:
                    raise AssertionError(f"{step_id}: cannot capture from empty response body")
                variables[name] = json_pointer_get(result.response_json, pointer)
            assert_step_expectations(step_id, step.get("expect") or {}, result, variables)


def load_case(case_file: Path, context_file: Path) -> Case:
    case = load_json(case_file)
    if case.get("schema") != "smithystache.example.test-case/v1":
        raise ValueError(f"unsupported test case schema in {case_file}")

    context = load_json(context_file)
    base_url = context.get("base_url")
    if not isinstance(base_url, str) or not base_url.strip():
        raise ValueError("server context requires a nonempty base_url string")
    server_variables = context.get("variables", {})
    if not isinstance(server_variables, dict):
        raise ValueError("server context variables must be an object")
    variables = merge_variables(case.get("variables"), server_variables)
    return Case(base_url.rstrip("/"), case["steps"], variables)


def main(
    description: str | None,
    run_case: Callable[[Path, Path], Coroutine[Any, Any, None]],
    client_error: type[Exception],
) -> int:
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("case_file", type=Path)
    parser.add_argument("context_file", type=Path)
    args = parser.parse_args()
    try:
        asyncio.run(run_case(args.case_file, args.context_file))
    except (AssertionError, OSError, ValueError, client_error) as error:
        print(f"{args.case_file.name}: {error}", file=sys.stderr)
        return 1
    print(f"{args.case_file.name}: ok")
    return 0
