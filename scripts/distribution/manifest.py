"""Build or check the dry-run executable manifest without running the CLI."""

import argparse
import json
from functools import cache
from pathlib import Path

from jsonschema import Draft202012Validator, ValidationError
from referencing import Registry, Resource

import assets
from assets import MANIFEST
from plugin_docs import validate_plugin_docs


TARGET = assets.BASELINE
SCHEMAS = Path(__file__).resolve().parent / "schemas/v1"


@cache
def validator() -> Draft202012Validator:
    # Draft v1 based on af5abb5b8b98462e424e75a1e272607395e78afe, with docsDir and local IDs.
    def schema(name):
        path = SCHEMAS / name
        document = assets.read_json(path) | {"$id": path.as_uri()}
        Draft202012Validator.check_schema(document)
        return document

    common = schema("common.schema.json")
    registry = Registry().with_resource(common["$id"], Resource.from_contents(common))
    return Draft202012Validator(schema("release.schema.json"), registry=registry)


def expected(directory: Path, version: str, target: str, *, docs_dir: str | None = None) -> dict:
    if target != TARGET:
        raise ValueError(f"unsupported manifest target: {target}")
    inventory = assets.verify(directory, version, target)

    def asset(name):
        return {"asset": name, "sha256": inventory["assets"][name]["sha256"]}

    return {
        "schemaVersion": 1,
        "name": "Smithplates",
        "authors": ["Jacob Barber"],
        "description": "Generate HTTP services and clients, SQL schemas and JPA entities from Smithy models.",
        "documentation": "https://github.com/Smithplates/Smithplates/blob/main/docs/usage/README.md",
        "keywords": ["http", "jpa", "sql"],
        "languages": list(assets.BUNDLED_LANGUAGES),
        "license": "MIT",
        "version": inventory["version"],
        "models": [asset(name) for name in assets.MODELS],
        "plugins": [{
            "name": "smithplates",
            **({"docsDir": docs_dir} if docs_dir is not None else {}),
            "protocol": "smithy-run-v1",
            "args": ["--settings", "{settings}", "--output", "{output}"],
            "targets": {target: asset(f"smithplates-{target}")},
        }],
    }


def validate(document: dict) -> None:
    try:
        validator().validate(document)
    except ValidationError as error:
        raise ValueError(f"{MANIFEST} {error.json_path}: {error.message}") from error
    if type(document["schemaVersion"]) is not int or not document["version"].isprintable():
        raise ValueError(f"{MANIFEST}: invalid schema or release version")
    validate_plugin_docs(document)


def stage(directory: Path, version: str, target: str, *, docs_dir: str | None = None) -> None:
    document = expected(directory, version, target, docs_dir=docs_dir)
    validate(document)
    (directory / MANIFEST).write_text(
        json.dumps(document, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


def verify(directory: Path, version: str, target: str) -> dict:
    document = assets.read_json(directory / MANIFEST)
    validate(document)
    # Restrict the broader schema to our exact invocation and six verified files.
    plugins = document.get("plugins", [])
    if len(plugins) != 1 or document != expected(
        directory, version, target, docs_dir=plugins[0].get("docsDir")
    ):
        raise ValueError(f"{MANIFEST}: expected Smithplates {version} for {target} and its assets")
    return document


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Verify a trusted Smithplates manifest and inventory.")
    parser.add_argument("directory", type=Path)
    parser.add_argument("version")
    parser.add_argument("target")
    args = parser.parse_args()
    try:
        verify(args.directory, args.version, args.target)
    except (OSError, ValueError) as error:
        raise SystemExit(f"Could not verify Smithplates: {error}") from error
    print("Manifest, CLI and five IDLs verified.")
