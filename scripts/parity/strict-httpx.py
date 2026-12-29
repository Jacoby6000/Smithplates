"""Stage reviewed typing references before generation, preserving the Scala fixtures."""

import hashlib
import sys
from pathlib import Path


def replace_once(data, old, new):
    if data.count(old) != 1:
        raise ValueError(f"Expected one occurrence of {old!r}")
    return data.replace(old, new)


def response_digests():
    references = {}
    for line in Path(__file__).with_name("python-httpx.sha256").read_text().splitlines():
        original, current, path = line.split("  ")
        if path in references or original == current or len(bytes.fromhex(current)) != 32:
            raise ValueError(f"Invalid response reference: {path}")
        references[path] = original, current
    return references


def main(destination):
    destination.mkdir()
    manifest = Path(__file__).with_name("v0.12.1.sha256")
    references = response_digests()
    runtime = "smithplates/codegen/http/bindings.py"
    runtime_digests = references.pop(runtime)
    models = bindings = clients = helpers = 0
    for line in manifest.read_text().splitlines():
        _, fixture = line.split("  ")
        if not fixture.startswith("templates/python/tests/http-"):
            continue
        root = Path(fixture) / "expected/src/generated"
        for path in root.rglob("*.py"):
            data = path.read_bytes()
            digests = None
            if path == root / runtime:
                digests = runtime_digests
                helpers += 1
            elif path.name == "model_validation.py":
                data = replace_once(
                    data,
                    b"from typing import cast",
                    b"from collections.abc import Callable\nfrom types import UnionType\nfrom typing import cast",
                )
                data = replace_once(
                    data,
                    b"from pydantic import BaseModel, TypeAdapter",
                    b"from pydantic import BaseModel, TypeAdapter\n\n"
                    b"# DESNOTE(jbarber, 2026-12-28): Mypy 2.1 cannot match UnionType to "
                    b"Pydantic 2.14's TypeForm parameter.\n"
                    b"_model_adapter = cast(Callable[[type[object] | UnionType], TypeAdapter[object]], TypeAdapter)",
                )
                data = replace_once(data, b"model_type: type[object]", b"model_type: type[object] | UnionType")
                data = replace_once(data, b"TypeAdapter(model_type)", b"_model_adapter(model_type)")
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
            elif path.match("client/client_response.py") or (
                path.match("client/*_client.py") and b"parse_client_response(" in data
            ):
                digests = references.pop(str(path))
                clients += 1
            else:
                continue
            if digests:
                original, current = digests
                if hashlib.sha256(data).hexdigest() != original:
                    raise ValueError(f"Changed Scala reference: {path}")
                path = path.with_suffix(".py.sha256")
                data = (current + "\n").encode()
            target = destination / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
    if references or (models, bindings, clients, helpers) != (25, 9, 25, 24):
        raise ValueError(f"Unexpected HTTPX changes: {models=}, {bindings=}, {clients=}, {helpers=}, {references=}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
