"""Stage or verify the native CLI and Smithy IDLs without unpacking an archive."""

import argparse
import hashlib
import json
from pathlib import Path


INVENTORY = "smithplates-assets.json"
MANIFEST = "rusty-smithy.json"
BUNDLED_LANGUAGES = ("java", "python", "rust", "typescript")
BASELINE = "x86_64-unknown-linux-gnu"
NATIVE_TARGETS = (
    BASELINE,
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)
MODELS = (
    "smithplates.codegen.http.client-bindings.smithy",
    "smithplates.codegen.http.model-policies.smithy",
    "smithplates.codegen.http.smithy",
    "smithplates.codegen.sql.service.smithy",
    "smithplates.codegen.sql.smithy",
)


def executable(target: str) -> str:
    if target not in NATIVE_TARGETS:
        raise ValueError(f"unsupported native target: {target}")
    return "smithplates.exe" if target.endswith("-windows-msvc") else "smithplates"


def standalone(target: str) -> str:
    return f"smithplates-{target}{Path(executable(target)).suffix}"


def members(target: str) -> dict[str, str]:
    """Map the six standalone filenames to their binary archive members."""
    return {standalone(target): f"bin/{executable(target)}"} | {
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
        path.chmod(0o755 if member.startswith("bin/") else 0o644)
        assets[name] = integrity(data)
    inventory = {"version": version, "target": target, "assets": assets}
    (directory / INVENTORY).write_text(
        json.dumps(inventory, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


def publish(stage: Path, directory: Path, target: str, *, include_manifest: bool) -> None:
    # Retire the previous manifest before replacing any file it describes.
    (directory / MANIFEST).unlink(missing_ok=True)
    for name in (*members(target), INVENTORY):
        (stage / name).replace(directory / name)
    if include_manifest:
        (stage / MANIFEST).replace(directory / MANIFEST)


def read_json(path: Path) -> dict:
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError(f"{path.name}: duplicate JSON key")
        return obj

    if path.is_symlink() or not path.is_file():
        raise ValueError(f"expected a regular file: {path.name}")
    document = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
    if not isinstance(document, dict):
        raise ValueError(f"{path.name}: expected a JSON object")
    return document


def verify(directory: Path, version: str, target: str) -> dict:
    inventory = read_json(directory / INVENTORY)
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
        entry = assets[name]
        if (not isinstance(entry, dict) or type(entry.get("size")) is not int
                or integrity(path.read_bytes()) != entry):
            raise ValueError(f"wrong SHA-256 or byte size: {name}")
    return inventory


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
