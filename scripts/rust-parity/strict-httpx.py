"""Derive the reviewed typing changes from pinned files alone, before generation."""

import re
import sys
from pathlib import Path


def replace_once(data, old, new):
    if data.count(old) != 1:
        raise ValueError(f"Expected one occurrence of {old!r}")
    return data.replace(old, new)


def route(data, alias):
    name = b"_cast_" if alias else b"cast"
    binding = b"cast as _cast_" if alias else b"cast"
    data = replace_once(data, b"from urllib.parse", b"from typing import " + binding + b"\nfrom urllib.parse")
    # Each affected method has one direct parser return. Use its pinned annotation.
    types = iter(re.findall(rb"^    \) -> (.+):$", data, re.M))

    def cast(match):
        return (
            b"        return " + name + b"(\n"
            b"            " + next(types) + b",\n"
            b"            parse_client_response(\n"
            b"                response,\n"
            b"                " + match[1] + b",\n"
            b"            ),\n"
            b"        )\n"
        )

    result, count = re.subn(
        rb"        return parse_client_response\(\n"
        rb"            response,\n"
        rb'            (OPERATION_HTTP_BINDINGS\["\w+"\]),\n'
        rb"        \)\n",
        cast,
        data,
    )
    if not count or next(types, None) is not None:
        raise ValueError("Expected one parser call per route method")
    return result, count


def main(destination):
    destination.mkdir()
    manifest = Path(__file__).with_name("v0.12.1.sha256")
    models = bindings = routes = calls = 0
    for line in manifest.read_text().splitlines():
        _, fixture = line.split("  ")
        if not fixture.startswith("templates/python/tests/http-"):
            continue
        root = Path(fixture) / "expected/src/generated/example"
        for path in root.glob("*/**/*.py"):
            data = path.read_bytes()
            if path.name == "model_validation.py":
                data = replace_once(
                    data, b"from typing import cast", b"from types import UnionType\nfrom typing import cast"
                )
                data = replace_once(data, b"model_type: type[object]", b"model_type: type[object] | UnionType")
                models += 1
            elif path.match("client/operation_bindings.py"):
                data = replace_once(
                    data,
                    b"OperationHttpBinding as ClientOperationHttpBinding",
                    b"OperationHttpBinding as _OperationHttpBinding",
                )
                data = replace_once(
                    data,
                    b"OPERATION_HTTP_BINDINGS:",
                    b"ClientOperationHttpBinding = _OperationHttpBinding\n\nOPERATION_HTTP_BINDINGS:",
                )
                bindings += 1
            elif path.match("client/*_client.py") and b"return parse_client_response(" in data:
                data, count = route(data, path.name == "warehouse_client.py")
                routes += 1
                calls += count
            else:
                continue
            target = destination / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
    if (models, bindings, routes, calls) != (25, 9, 7, 28):
        raise ValueError(f"Unexpected HTTPX changes: {models=}, {bindings=}, {routes=}, {calls=}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
