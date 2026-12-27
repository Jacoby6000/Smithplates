"""Stage or verify the flat Linux CLI and Smithy IDLs without unpacking an archive."""

import argparse
import hashlib
import json
from pathlib import Path


INVENTORY = "smithplates-assets.json"
MODELS = (
    "smithplates.codegen.http.client-bindings.smithy",
    "smithplates.codegen.http.model-policies.smithy",
    "smithplates.codegen.http.smithy",
    "smithplates.codegen.sql.service.smithy",
    "smithplates.codegen.sql.smithy",
)


def members(target: str) -> dict[str, str]:
    """Map the six supported filenames to their binary archive members."""
    if not target.endswith("-linux-gnu") or Path(target).name != target:
        raise ValueError(f"expected a Linux GNU target, got {target}")
    return {f"smithplates-{target}": "bin/smithplates"} | {
        name: f"models/{name}" for name in MODELS
    }


def integrity(data: bytes) -> dict:
    return {"sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}


def stage(directory: Path, version: str, target: str, distribution: dict[str, bytes]) -> None:
    if {path for path in distribution if path.startswith("models/")} != {
        f"models/{name}" for name in MODELS
    }:
        raise ValueError("expected the five canonical Smithplates IDLs")
    assets = {}
    for name, member in members(target).items():
        data = distribution[member]
        path = directory / name
        path.write_bytes(data)
        path.chmod(0o755 if member == "bin/smithplates" else 0o644)
        assets[name] = integrity(data)
    inventory = {"version": version, "target": target, "assets": assets}
    (directory / INVENTORY).write_text(
        json.dumps(inventory, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


def verify(directory: Path, version: str, target: str) -> None:
    path = directory / INVENTORY
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"expected a regular file: {INVENTORY}")
    inventory = json.loads(path.read_bytes())
    if not isinstance(inventory, dict):
        raise ValueError(f"{INVENTORY}: expected a JSON object")
    if inventory.get("version") != version or inventory.get("target") != target:
        raise ValueError(f"{INVENTORY}: expected Smithplates {version} for {target}")
    expected = members(target)
    assets = inventory.get("assets")
    if not isinstance(assets, dict) or assets.keys() != expected.keys():
        raise ValueError(f"{INVENTORY}: unexpected or missing assets")
    for name in expected:
        path = directory / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"expected a regular file: {name}")
        if integrity(path.read_bytes()) != assets[name]:
            raise ValueError(f"wrong SHA-256 or byte size: {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Verify a trusted Smithplates asset inventory.")
    parser.add_argument("directory", type=Path)
    parser.add_argument("version")
    parser.add_argument("target")
    args = parser.parse_args()
    try:
        verify(args.directory, args.version, args.target)
    except (OSError, ValueError) as error:
        raise SystemExit(f"Could not verify Smithplates: {error}") from error
    print("Standalone CLI and five IDLs verified.")
