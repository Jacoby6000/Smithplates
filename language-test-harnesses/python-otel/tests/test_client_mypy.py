"""Compare whole client packages with and without telemetry under the same lock."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
PYTHON = ROOT / "language-test-harnesses/python"
GENERATOR = ROOT / os.environ.get("SMITHPLATES_BIN", "rust/target/debug/smithplates")


def model(websocket: bool) -> str:
    operations = ["Read", "Watch"] if websocket else ["Read"]
    shapes = {
        "sample#Files": {
            "type": "service",
            "version": "1",
            "traits": {"smithplates.codegen.http#httpService": {}},
            "operations": [{"target": f"sample#{name}"} for name in operations],
        },
        "sample#Read": {
            "type": "operation",
            "traits": {
                "smithy.api#readonly": {},
                "smithy.api#tags": ["files"],
                "smithy.api#http": {"method": "GET", "uri": "/files"},
            },
            "output": {"target": "sample#Item"},
        },
        "sample#Item": {
            "type": "structure",
            "members": {"count": {"target": "smithy.api#Integer", "traits": {"smithy.api#required": {}}}},
        },
    }
    if websocket:
        shapes["sample#Watch"] = {
            "type": "operation",
            "traits": {
                "smithplates.codegen.http#websocket": {},
                "smithy.api#tags": ["files"],
                "smithy.api#http": {"method": "GET", "uri": "/watch"},
            },
            "input": {"target": "sample#Item"},
            "output": {"target": "sample#Item"},
        }
    return json.dumps({"smithy": "2.0", "shapes": shapes})


RECEIVE_TYPES = """\
from typing import assert_type
from generated.sample.files.client.websocket_client import WatchConnection
from generated.sample.item import Item

async def consume(connection: WatchConnection) -> None:
    assert_type(await connection.receive(), Item)
    async with connection.receive_scoped() as message:
        assert_type(message, Item)
"""


def diagnostics(src: Path, cache: Path) -> list[str]:
    # Use the Python harness's locked checker with this harness's installed packages.
    mypy = ["uv", "run", "--locked", "--project", PYTHON, "mypy"]
    result = subprocess.run(
        [
            *mypy,
            "--strict",
            "--explicit-package-bases",
            "--config-file",
            PYTHON / "pyproject.toml",
            "--python-executable",
            sys.executable,
            "--cache-dir",
            cache,
            "--no-error-summary",
            src,
        ],
        cwd=src,
        text=True,
        capture_output=True,
    )
    if result.returncode:
        assert result.returncode == 1 and ": error:" in result.stdout, result.stderr + result.stdout
    return sorted(result.stdout.splitlines())


@pytest.mark.parametrize("library", ["httpx", "httpx2"])
@pytest.mark.parametrize("mode", ["async", "sync", "both"])
@pytest.mark.parametrize("websocket", [False, True], ids=["rest", "websocket"])
def test_client_mypy(tmp_path, tmp_path_factory, library, mode, websocket):
    projected = model(websocket)
    http = {
        "rootNamespace": "generated",
        "client": {"httpLibrary": library, "mode": mode},
        "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}],
    }

    def generate(variant: str, **flags: bool) -> Path:
        settings = tmp_path / "settings.json"
        settings.write_text(json.dumps({"python": {"http": http, "openTelemetry": flags}}))
        output = tmp_path / variant
        subprocess.run(
            [GENERATOR, "--settings", settings, "--output", output],
            input=projected,
            text=True,
            check=True,
        )
        return output / "src"

    cache = tmp_path_factory.getbasetemp() / "mypy"
    disabled = generate("disabled", enabled=False)
    for path in disabled.rglob("*.py"):
        text = path.read_text()
        assert "_otel" not in text and "opentelemetry" not in text, path
    baseline = diagnostics(disabled, cache)
    # The shared model validator can report a Pydantic version-specific diagnostic.
    assert all(line.startswith("generated/sample/files/model_validation.py:") for line in baseline), baseline

    for variant in ("traces", "metrics", "both"):
        src = generate(variant, enabled=True, traces=variant != "metrics", metrics=variant != "traces")
        assert (src / "generated/smithplates/codegen/_otel_websocket.py").is_file()
        if websocket:
            (src / "consume.py").write_text(RECEIVE_TYPES)
        assert diagnostics(src, cache) == baseline, variant
