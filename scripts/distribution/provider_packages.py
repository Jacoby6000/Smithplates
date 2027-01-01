#!/usr/bin/env python3
"""Verify standalone provider release packages and run them offline.

Standalone HTTP providers depend only on the feature-core HTTP model package;
SQL Python and JPA depend only on the feature-core SQL model package. This
fixture:

- validates provider release manifests, staged assets and release workflow
  dependency declarations without allowing `Smithplates/Smithplates` in the
  dependency graph;
- stages feature-core model packages with the feature-core checkout scripts or
  the existing `model_packages` helpers and rejects missing, tampered,
  rehashed or version-mismatched model assets before any provider executes;
- projects feature-specific fixture models through the pinned Smithy CLI using
  only the model package for that feature;
- runs explicit standalone provider binaries offline against the projected
  fixtures with no aggregate executable invocation.

Only the Python standard library is required. Pass explicit package and
checkout paths, as with the model package fixture.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
from ipaddress import IPv4Address, IPv6Address
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_packages  # noqa: E402
from plugin_docs import source_files, validate_plugin_docs  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-unknown-linux-gnu"
OWNER_ID = "375451887"
DEPENDENCY_TAG = "v0.1.0"
MODEL_VERSION = "0.1.0"
SCHEMA_VERSION = 1
VERSION_PATTERN = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
SHA256_PATTERN = re.compile(r"^[a-f0-9]{64}$")
DNS_LABEL = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", re.IGNORECASE | re.ASCII)
COORDINATE_PATTERN = re.compile(
    r"^(?P<repository>[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}):"
    r"(?P<tag>[A-Za-z0-9][A-Za-z0-9._+-]{0,254})$"
)
MANIFEST = "rusty-smithy.json"
CHECKOUT_ACTION = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
UPLOAD_ACTION = "actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9"
STAGE_ACTION = (
    "Smithplates/rusty-smithy-registry-impl/actions/stage@"
    "256a0025bf48437953bacbaa8c151bfb511fa2ab"
)
PUBLISH_ACTION = (
    "Smithplates/rusty-smithy-registry-impl/actions/publish-release@"
    "256a0025bf48437953bacbaa8c151bfb511fa2ab"
)
REQUEST_ACTION = (
    "Smithplates/rusty-smithy-registry-impl/actions/request-registration@"
    "256a0025bf48437953bacbaa8c151bfb511fa2ab"
)

PROVIDERS = {
    "smithplates-http-rust": {
        "repository": "Smithplates/smithplates-http-rust",
        "repository_id": "1519079354",
        "feature": "http",
        "dependency_repository": "Smithplates/smithplates-http-core",
        "fixture_settings": {
            "rust": {
                "http": {
                    "client": {"httpLibrary": "reqwest"},
                    "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}],
                }
            }
        },
        "fixture_output": "src/generated/models.rs",
        "fixture_grep": "pub struct Item",
        "smoke": {
            "settings": "tests/fixtures/bindings.json",
            "model": "tests/fixtures/files.json",
            "output": "src/files/bindings.rs",
            "grep": "pub struct FileInput",
        },
    },
    "smithplates-http-python": {
        "repository": "Smithplates/smithplates-http-python",
        "repository_id": "1519079356",
        "feature": "http",
        "dependency_repository": "Smithplates/smithplates-http-core",
        "fixture_settings": {
            "python": {
                "http": {
                    "client": {"httpLibrary": "httpx"},
                    "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}],
                }
            }
        },
        "fixture_output": "src/example/item.py",
        "fixture_grep": "class Item",
        "smoke": {
            "settings": "tests/fixtures/http-httpx2-client-api/settings.json",
            "model": "tests/fixtures/http-httpx2-client-api/model.json",
            "output": "src/generated/example/widget_output.py",
            "grep": "class WidgetOutput",
        },
    },
    "smithplates-http-typescript": {
        "repository": "Smithplates/smithplates-http-typescript",
        "repository_id": "1519079348",
        "feature": "http",
        "dependency_repository": "Smithplates/smithplates-http-core",
        "fixture_settings": {
            "typescript": {
                "http": {
                    "client": {"httpLibrary": "fetch"},
                    "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}],
                }
            }
        },
        "fixture_output": "src/example/item.ts",
        "fixture_grep": "export interface Item",
        "smoke": {
            "settings": "tests/fixtures/settings.json",
            "model": "tests/fixtures/warehouse.json",
            "output": "src/generated/example/warehouseApi/client/clientRegistry.ts",
            "grep": "createApiClients",
        },
    },
    "smithplates-sql-python": {
        "repository": "Smithplates/smithplates-sql-python",
        "repository_id": "1519091848",
        "feature": "sql",
        "dependency_repository": "Smithplates/smithplates-sql-core",
        "fixture_settings": {
            "python": {
                "sql": {
                    "outputs": [
                        {"sourceOutputDir": "sql", "testOutputDir": "sql_tests"}
                    ]
                }
            }
        },
        "fixture_output": "sql/example/models/inventory_models.py",
        "fixture_grep": "class Item",
        "smoke": {
            "settings": "tests/settings.json",
            "model": "tests/models/sql-enums.json",
            "output": "src/generated/example/task_repository_protocol.py",
            "grep": "class TaskRepositoryServiceProtocol",
        },
    },
    "smithplates-jpa-java": {
        "repository": "Smithplates/smithplates-jpa-java",
        "repository_id": "1519091850",
        "feature": "sql",
        "dependency_repository": "Smithplates/smithplates-sql-core",
        "fixture_settings": {
            "java": {
                "sql": {
                    "outputs": [
                        {"sourceOutputDir": "src", "testOutputDir": "tests"}
                    ]
                }
            }
        },
        "fixture_output": "src/generated/example/Item.java",
        "fixture_grep": "public class Item",
        "smoke": {
            "settings": "tests/sql-entities/settings.json",
            "model": "tests/sql-entities/model.json",
            "output": "src/generated/example/accounts/Account.java",
            "grep": "public class Account",
        },
    },
}
FEATURE_MODELS = {
    "http": model_packages.FEATURES["http"]["models"],
    "sql": model_packages.FEATURES["sql"]["models"],
}
FEATURE_PACKAGE_NAMES = {
    "http": "smithplates-http-models",
    "sql": "smithplates-sql-models",
}
FEATURE_FIXTURES = {
    "http": ROOT / "scripts/distribution/provider-http-fixture.smithy",
    "sql": ROOT / "scripts/distribution/provider-sql-fixture.smithy",
}


def json_bytes(document: dict) -> bytes:
    return (json.dumps(document, indent=2, sort_keys=True) + "\n").encode("utf-8")


def read_json(path: Path) -> dict:
    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError(f"{path.name}: duplicate JSON key")
        return obj

    if path.is_symlink() or not path.is_file():
        raise ValueError(f"expected a regular file: {path.name}")
    try:
        document = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)
    except json.JSONDecodeError as error:
        raise ValueError(f"{path.name}: invalid JSON: {error}") from error
    if not isinstance(document, dict):
        raise ValueError(f"{path.name}: expected a JSON object")
    return document


def validate_version(version: object) -> str:
    if not isinstance(version, str) or not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"invalid release version: {version!r}")
    return version


def expected_dependencies(provider: str) -> list[dict[str, str]]:
    spec = PROVIDERS[provider]
    return [
        {
            "repository": spec["dependency_repository"],
            "tag": DEPENDENCY_TAG,
        }
    ]


def validate_coordinate_line(line: str) -> dict[str, str]:
    match = COORDINATE_PATTERN.fullmatch(line)
    if not match:
        raise ValueError(f"invalid dependency coordinate: {line!r}")
    repository, tag = match.group("repository"), match.group("tag")
    if repository.lower() == "smithplates/smithplates":
        raise ValueError("aggregate Smithplates/Smithplates dependency is forbidden")
    if ".." in tag or not tag.startswith("v"):
        raise ValueError(f"dependency tag must be exact vX.Y.Z: {tag!r}")
    return {"repository": repository, "tag": tag}


def parse_workflow_dependencies(text: str) -> list[dict[str, str]]:
    pattern = re.compile(
        r"(?m)^(?P<indent>[ \t]*)dependencies:[ \t]*&dependencies[ \t]*\|-[ \t]*\n"
        r"(?P<body>(?:(?P=indent)[ \t]+[^\n]*(?:\n|$))+)"
    )
    matches = list(pattern.finditer(text))
    if len(matches) != 1:
        raise ValueError("release workflow must declare one anchored dependencies block")
    lines = [
        line.strip()
        for line in matches[0].group("body").splitlines()
        if line.strip()
    ]
    if not lines:
        raise ValueError("release workflow dependencies block is empty")
    dependencies = []
    seen = set()
    for line in lines:
        coordinate = validate_coordinate_line(line)
        key = coordinate["repository"].lower()
        if key in seen:
            raise ValueError(f"duplicate workflow dependency: {coordinate['repository']}")
        seen.add(key)
        dependencies.append(coordinate)
    if not re.search(r"(?m)^[ \t]*dependencies: \*dependencies[ \t]*$", text):
        raise ValueError("publish job must reuse the anchored dependencies")
    return dependencies


def validate_workflow(path: Path, provider: str, *, checkout: Path | None = None) -> list[dict[str, str]]:
    spec = PROVIDERS[provider]
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"expected a regular release workflow: {path}")
    text = path.read_text(encoding="utf-8")
    dependencies = parse_workflow_dependencies(text)
    if dependencies != expected_dependencies(provider):
        raise ValueError(
            f"{provider}: workflow dependencies must be exactly "
            + ", ".join(
                f"{entry['repository']}:{entry['tag']}"
                for entry in expected_dependencies(provider)
            )
        )
    for snippet in (
        "pull_request:",
        "workflow_dispatch:",
        "tags: ['v[0-9]+.[0-9]+.[0-9]+']",
        CHECKOUT_ACTION,
        STAGE_ACTION,
        PUBLISH_ACTION,
        REQUEST_ACTION,
        UPLOAD_ACTION,
        "vars.SMITHPLATES_RELEASES_ENABLED == 'true'",
        "github.event_name == 'push' && github.ref_type == 'tag' && github.ref_protected",
        "github.event.created && !github.event.deleted && !github.event.forced",
        "github.run_attempt == '1'",
        "github.server_url == 'https://github.com'",
        f"github.repository == '{spec['repository']}'",
        f"github.repository_id == '{spec['repository_id']}'",
        f"github.repository_owner_id == '{OWNER_ID}'",
        "github.event.repository.visibility == 'public' && !github.event.repository.fork",
        "environment: plugin-release",
        "environment: registry-request",
        f"binary: target/release/{provider}",
        f"plugin: {provider}",
    ):
        if snippet not in text:
            raise ValueError(f"{provider}: release workflow is missing: {snippet}")
    for field, expected in (
        ("github.repository_id", spec["repository_id"]),
        ("repository-id", spec["repository_id"]),
        ("owner-id", OWNER_ID),
    ):
        pattern = {
            "github.repository_id": r"github\.repository_id == '([^']+)'",
            "repository-id": r"(?m)^[ \t]*repository-id: '([^']+)'[ \t]*$",
            "owner-id": r"(?m)^[ \t]*owner-id: '([^']+)'[ \t]*$",
        }[field]
        values = re.findall(pattern, text)
        if not values or any(value != expected for value in values):
            raise ValueError(f"{provider}: release workflow has wrong {field}")
    if len(re.findall(r"repository-id: '" + re.escape(spec["repository_id"]) + "'", text)) < 2:
        raise ValueError(f"{provider}: publish and request jobs must both pin repository-id")
    smoke = spec["smoke"]
    for token in (smoke["settings"], smoke["model"], smoke["output"], smoke["grep"]):
        if token not in text:
            raise ValueError(f"{provider}: release workflow is missing smoke fixture token: {token}")
    if checkout is not None:
        for key in ("settings", "model"):
            relative = smoke[key]
            candidate = checkout / relative
            if candidate.is_symlink() or not candidate.is_file():
                raise ValueError(f"{provider}: missing smoke fixture file: {relative}")
    return dependencies


def cargo_package(checkout: Path, provider: str) -> dict[str, str]:
    path = checkout / "Cargo.toml"
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"{provider}: missing regular Cargo.toml")
    try:
        package = tomllib.loads(path.read_text(encoding="utf-8")).get("package")
    except tomllib.TOMLDecodeError as error:
        raise ValueError(f"{provider}: invalid Cargo.toml: {error}") from error
    if not isinstance(package, dict):
        raise ValueError(f"{provider}: expected [package] in Cargo.toml")
    fields = {}
    for key in ("name", "version", "description", "license"):
        value = package.get(key)
        if not isinstance(value, str) or not value.strip() or not value.isprintable():
            raise ValueError(f"{provider}: expected printable package.{key} in Cargo.toml")
        fields[key] = value
    if fields["name"] != provider:
        raise ValueError(f"{provider}: Cargo.toml names {fields['name']}")
    validate_version(fields["version"])
    return fields


def verify_provider_checkout(checkout: Path, provider: str) -> dict:
    if checkout.is_symlink() or not checkout.is_dir():
        raise ValueError(f"{provider}: expected a provider checkout directory: {checkout}")
    workflow = checkout / ".github/workflows/release.yml"
    dependencies = validate_workflow(workflow, provider, checkout=checkout)
    package = cargo_package(checkout, provider)
    return {"cargo": package, "workflow_dependencies": dependencies}


def validate_documentation(link: object) -> None:
    if (
        not isinstance(link, str) or not link.isprintable()
        or not re.fullmatch(r"https://[^\s/]+(/\S*)?", link)
    ):
        raise ValueError("documentation must be an HTTPS URL")
    try:
        url = urlsplit(link)
        host = url.hostname
        if (
            not host or "%" in host or url.username is not None or url.port == 0
            or url.netloc.endswith(":") or "\\" in url.netloc
        ):
            raise ValueError
        if ":" in host:
            IPv6Address(host)
        else:
            name = host.encode("idna").decode("ascii").removesuffix(".")
            if name.rsplit(".", 1)[-1].isdigit():
                IPv4Address(name)
            elif len(name) > 253 or not all(DNS_LABEL.fullmatch(part) for part in name.split(".")):
                raise ValueError
    except ValueError:
        raise ValueError("invalid documentation host or port") from None


def validate_release_manifest(
    document: object,
    provider: str,
    *,
    expected_version: str | None = None,
    binary_path: Path | None = None,
) -> dict:
    if not isinstance(document, dict):
        raise ValueError(f"{provider}: expected a JSON manifest object")
    expected_keys = {
        "schemaVersion",
        "name",
        "version",
        "description",
        "license",
        "authors",
        "dependencies",
        "plugins",
    }
    if set(document) - {"documentation"} != expected_keys:
        raise ValueError(
            f"{provider}: manifest must contain exactly schemaVersion, name, version, "
            "description, license, authors, dependencies and plugins, plus optional documentation"
        )
    if type(document["schemaVersion"]) is not int or document["schemaVersion"] != SCHEMA_VERSION:
        raise ValueError(f"{provider}: unsupported manifest schemaVersion")
    if document["name"] != provider:
        raise ValueError(f"{provider}: manifest name must be {provider}")
    version = validate_version(document["version"])
    if expected_version is not None and version != expected_version:
        raise ValueError(
            f"{provider}: manifest version {version} differs from expected {expected_version}"
        )
    for key in ("description", "license"):
        value = document[key]
        if not isinstance(value, str) or not value.strip() or not value.isprintable():
            raise ValueError(f"{provider}: manifest {key} must be a printable string")
        if "Smithplates/Smithplates" in value:
            raise ValueError(f"{provider}: unexpected aggregate reference in {key}")
    if document["authors"] != ["Smithplates contributors"]:
        raise ValueError(f"{provider}: unexpected manifest authors")
    if "documentation" in document:
        validate_documentation(document["documentation"])
    dependencies = document["dependencies"]
    if not isinstance(dependencies, list):
        raise ValueError(f"{provider}: manifest dependencies must be an array")
    for dependency in dependencies:
        if not isinstance(dependency, dict) or set(dependency) != {"repository", "tag"}:
            raise ValueError(f"{provider}: invalid dependency entry")
        if (
            not isinstance(dependency["repository"], str)
            or not isinstance(dependency["tag"], str)
            or not COORDINATE_PATTERN.fullmatch(
                f"{dependency['repository']}:{dependency['tag']}"
            )
        ):
            raise ValueError(f"{provider}: invalid dependency coordinate")
        if dependency["repository"].lower() == "smithplates/smithplates":
            raise ValueError("aggregate Smithplates/Smithplates dependency is forbidden")
    if dependencies != expected_dependencies(provider):
        raise ValueError(
            f"{provider}: dependencies must be exactly "
            + ", ".join(
                f"{entry['repository']}:{entry['tag']}"
                for entry in expected_dependencies(provider)
            )
        )
    plugins = document["plugins"]
    if not isinstance(plugins, list) or len(plugins) != 1:
        raise ValueError(f"{provider}: manifest must declare exactly one plugin")
    plugin = plugins[0]
    if not isinstance(plugin, dict) or set(plugin) - {"docsDir"} != {
        "name", "protocol", "args", "targets"
    }:
        raise ValueError(f"{provider}: invalid plugin declaration")
    if plugin["name"] != provider:
        raise ValueError(f"{provider}: plugin name must be {provider}")
    validate_plugin_docs(document)
    if plugin["protocol"] != "smithy-run-v1":
        raise ValueError(f"{provider}: expected plugin protocol smithy-run-v1")
    if plugin["args"] != ["--settings", "{settings}", "--output", "{output}"]:
        raise ValueError(f"{provider}: unexpected plugin arguments")
    targets = plugin["targets"]
    if not isinstance(targets, dict) or list(targets) != [TARGET]:
        raise ValueError(f"{provider}: expected only target {TARGET}")
    target = targets[TARGET]
    if not isinstance(target, dict) or set(target) != {"asset", "sha256"}:
        raise ValueError(f"{provider}: invalid target asset entry")
    expected_asset = f"{provider}-{TARGET}"
    if target["asset"] != expected_asset:
        raise ValueError(f"{provider}: target asset must be {expected_asset}")
    if not isinstance(target["sha256"], str) or not SHA256_PATTERN.fullmatch(target["sha256"]):
        raise ValueError(f"{provider}: invalid target SHA-256")
    if binary_path is not None:
        if binary_path.is_symlink() or not binary_path.is_file():
            raise ValueError(f"{provider}: expected a regular provider binary")
        info = binary_path.lstat()
        if not info.st_mode & stat.S_IXUSR:
            raise ValueError(f"{provider}: expected an executable provider binary")
        data = binary_path.read_bytes()
        if hashlib.sha256(data).hexdigest() != target["sha256"]:
            raise ValueError(f"{provider}: binary SHA-256 differs from manifest")
    return document


def load_provider_package(
    directory: Path,
    provider: str,
    *,
    expected_version: str | None = None,
    binary_path: Path | None = None,
) -> tuple[dict, Path]:
    expected_asset = f"{provider}-{TARGET}"
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError(f"{provider}: expected a staged release directory: {directory}")
    entries = sorted(directory.iterdir(), key=lambda path: path.name)
    names = [entry.name for entry in entries]
    if set(names) != {MANIFEST, expected_asset} or len(names) != 2:
        raise ValueError(f"{provider}: staged release has unexpected or missing files")
    for entry in entries:
        if entry.is_symlink() or not entry.is_file():
            raise ValueError(f"{provider}: expected regular staged release files")
    asset = directory / expected_asset
    manifest = validate_release_manifest(
        read_json(directory / MANIFEST),
        provider,
        expected_version=expected_version,
        binary_path=asset,
    )
    if binary_path is not None:
        if binary_path.is_symlink() or not binary_path.is_file():
            raise ValueError(f"{provider}: expected a regular provider binary")
        if binary_path.read_bytes() != asset.read_bytes():
            raise ValueError(f"{provider}: supplied binary differs from staged asset")
    return manifest, asset


def verify_dependency_graph(
    provider: str,
    manifest: dict,
    package_manifests: dict[str, dict],
) -> dict:
    spec = PROVIDERS[provider]
    dependencies = manifest.get("dependencies")
    if not isinstance(dependencies, list):
        raise ValueError(f"{provider}: manifest dependencies must be an array")
    for dependency in dependencies:
        if not isinstance(dependency, dict) or set(dependency) != {"repository", "tag"}:
            raise ValueError(f"{provider}: invalid dependency entry")
        if dependency["repository"].lower() == "smithplates/smithplates":
            raise ValueError("aggregate Smithplates/Smithplates dependency is forbidden")
    if dependencies != expected_dependencies(provider):
        raise ValueError(
            f"{provider}: dependency graph must contain only {spec['dependency_repository']}:{DEPENDENCY_TAG}"
        )
    feature = spec["feature"]
    model_manifest = package_manifests.get(feature)
    if not isinstance(model_manifest, dict):
        raise ValueError(f"{provider}: missing verified {feature} model package")
    if set(model_manifest) != {"schemaVersion", "name", "feature", "version", "models"}:
        raise ValueError(f"{provider}: model package manifest must contain only models")
    if model_manifest["name"] != FEATURE_PACKAGE_NAMES[feature]:
        raise ValueError(f"{provider}: wrong {feature} model package name")
    if model_manifest["feature"] != feature:
        raise ValueError(f"{provider}: wrong {feature} model package feature")
    if model_manifest["version"] != MODEL_VERSION:
        raise ValueError(
            f"{provider}: model package version {model_manifest['version']} "
            f"differs from dependency tag {DEPENDENCY_TAG}"
        )
    if DEPENDENCY_TAG != f"v{MODEL_VERSION}":
        raise ValueError("dependency tag and model package version are misaligned")
    model_names = [entry["asset"] for entry in model_manifest["models"]]
    if model_names != list(FEATURE_MODELS[feature]):
        raise ValueError(f"{provider}: model package does not contain the canonical {feature} models")
    nodes = [provider, model_manifest["name"]]
    if any(node.lower() == "smithplates/smithplates" for node in nodes):
        raise ValueError("aggregate Smithplates/Smithplates dependency is forbidden")
    return {
        "provider": provider,
        "dependencies": dependencies,
        "packages": nodes,
        "models": model_names,
    }


def verify_feature_package(
    directory: Path,
    feature: str,
    *,
    version: str = MODEL_VERSION,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
) -> dict:
    return model_packages.verify_package(
        directory,
        feature,
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )


def stage_feature_package_from_checkout(checkout: Path, directory: Path) -> Path:
    if checkout.is_symlink() or not checkout.is_dir():
        raise ValueError(f"expected a feature-core checkout: {checkout}")
    script = checkout / "scripts/model_package.py"
    if script.is_symlink() or not script.is_file():
        raise ValueError(f"missing feature-core model package script: {script}")
    completed = subprocess.run(
        [sys.executable, "-B", str(script), "stage", str(directory)],
        cwd=checkout,
        capture_output=True,
        text=True,
    )
    if completed.returncode != 0:
        raise ValueError(
            "feature-core model package staging failed: "
            + (completed.stderr.strip() or completed.stdout.strip())
        )
    return directory


def project_feature_model(
    feature: str,
    package: Path,
    destination: Path,
    *,
    version: str = MODEL_VERSION,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
    root: Path = ROOT,
) -> dict:
    verify_feature_package(
        package,
        feature,
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    fixture_model = FEATURE_FIXTURES[feature]
    if fixture_model.is_symlink() or not fixture_model.is_file():
        raise ValueError(f"missing {feature} provider fixture model: {fixture_model}")
    package = package.resolve()
    model_paths = [
        *(package / name for name in FEATURE_MODELS[feature]),
        fixture_model.resolve(),
    ]
    command = [*model_packages.resolve_smithy(root), "ast", "--no-config", *map(str, model_paths)]
    completed = subprocess.run(command, cwd=root, capture_output=True, text=True)
    if completed.returncode != 0:
        raise ValueError(
            f"{feature} provider Smithy projection failed: "
            + (completed.stderr.strip() or completed.stdout.strip())
        )
    try:
        projected = json.loads(completed.stdout)
    except json.JSONDecodeError as error:
        raise ValueError(f"{feature} provider projection returned invalid JSON: {error}") from error
    shapes = projected.get("shapes")
    if not isinstance(shapes, dict):
        raise ValueError(f"{feature} provider projection has no shapes object")
    if feature == "http":
        for shape_id in (
            "smithplates.codegen.http#httpService",
            "smithplates.codegen.http#modelPolicy",
            "smithplates.codegen.http#omitUnset",
        ):
            if shape_id not in shapes:
                raise ValueError(f"HTTP projection is missing trait shape {shape_id}")
        if "smithplates.codegen.http#httpService" not in shapes["example#Inventory"].get("traits", {}):
            raise ValueError("HTTP projection did not apply httpService")
        if "smithplates.codegen.http#omitUnset" not in shapes["example#Read"].get("traits", {}):
            raise ValueError("HTTP projection did not apply omitUnset")
        if "smithplates.codegen.http#modelPolicy" not in shapes["example#Item"].get("traits", {}):
            raise ValueError("HTTP projection did not apply modelPolicy")
    else:
        for shape_id in (
            "smithplates.codegen.sql#sqlService",
            "smithplates.codegen.sql#sqlTable",
            "smithplates.codegen.sql#sqlPrimaryKey",
        ):
            if shape_id not in shapes:
                raise ValueError(f"SQL projection is missing trait shape {shape_id}")
        if "smithplates.codegen.sql#sqlService" not in shapes["example#Inventory"].get("traits", {}):
            raise ValueError("SQL projection did not apply sqlService")
        if "smithplates.codegen.sql#sqlTable" not in shapes["example#Item"].get("traits", {}):
            raise ValueError("SQL projection did not apply sqlTable")
        member_traits = (
            shapes["example#Item"].get("members", {}).get("title", {}).get("traits", {})
        )
        if "smithplates.codegen.sql#sqlPrimaryKey" not in member_traits:
            raise ValueError("SQL projection did not apply sqlPrimaryKey")
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(completed.stdout, encoding="utf-8")
    return projected


def read_executable(path: Path, *, provider: str) -> bytes:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"{provider}: expected a regular executable binary: {path}")
    info = path.lstat()
    if not info.st_mode & stat.S_IXUSR:
        raise ValueError(f"{provider}: provider binary is not executable: {path}")
    if info.st_size == 0:
        raise ValueError(f"{provider}: provider binary is empty: {path}")
    return path.read_bytes()


def prepare_staging_directory(directory: Path, provider: str) -> None:
    if directory.is_symlink() or (directory.exists() and any(directory.iterdir())):
        raise ValueError(f"{provider}: staging directory must be empty: {directory}")
    directory.mkdir(parents=True, exist_ok=True)


def staging_guide_files(checkout: Path, docs_dir: str | None) -> dict[Path, bytes]:
    if docs_dir is None:
        return {}
    if isinstance(docs_dir, str) and docs_dir.partition("/")[0] == "dist":
        raise ValueError("docsDir must be outside dist/ because registry staging creates it")
    files = source_files(checkout, docs_dir)
    return {Path(docs_dir, name): content for name, content in files.items()}


def stage_package_equivalent(
    directory: Path,
    checkout: Path,
    provider: str,
    *,
    binary: Path | None = None,
    version: str | None = None,
    docs_dir: str | None = None,
) -> Path:
    """Write a staged release directory equivalent to rusty-smithy stage.py."""
    staging_guide_files(checkout, docs_dir)
    package = cargo_package(checkout, provider)
    package_version = validate_version(version if version is not None else package["version"])
    source = binary if binary is not None else checkout / "target/release" / provider
    data = read_executable(source, provider=provider)
    asset_name = f"{provider}-{TARGET}"
    manifest = validate_release_manifest(
        {
            "schemaVersion": SCHEMA_VERSION,
            **package,
            "version": package_version,
            "authors": ["Smithplates contributors"],
            "dependencies": expected_dependencies(provider),
            "plugins": [
                {
                    "name": provider,
                    **({"docsDir": docs_dir} if docs_dir is not None else {}),
                    "protocol": "smithy-run-v1",
                    "args": ["--settings", "{settings}", "--output", "{output}"],
                    "targets": {
                        TARGET: {
                            "asset": asset_name,
                            "sha256": hashlib.sha256(data).hexdigest(),
                        }
                    },
                }
            ],
        },
        provider,
        expected_version=package_version,
    )
    prepare_staging_directory(directory, provider)
    asset = directory / asset_name
    asset.write_bytes(data)
    asset.chmod(0o755)
    os.utime(asset, (0, 0))
    if read_executable(asset, provider=provider) != data:
        raise ValueError(f"{provider}: staged binary differs from the release build")
    path = directory / MANIFEST
    path.write_bytes(json_bytes(manifest))
    path.chmod(0o644)
    os.utime(path, (0, 0))
    return directory


def stage_with_registry_script(
    script: Path,
    checkout: Path,
    provider: str,
    directory: Path,
    *,
    binary: Path | None = None,
    docs_dir: str | None = None,
) -> Path:
    """Run the pinned registry stage.py in an isolated staging directory."""
    if script.is_symlink() or not script.is_file():
        raise ValueError(f"missing registry stage script: {script}")
    guide = staging_guide_files(checkout, docs_dir)
    package = cargo_package(checkout, provider)
    source = binary if binary is not None else checkout / "target/release" / provider
    data = read_executable(source, provider=provider)
    prepare_staging_directory(directory, provider)
    for path, content in guide.items():
        destination = directory / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(content)
    shutil.copyfile(checkout / "Cargo.toml", directory / "Cargo.toml")
    target = directory / "target/release" / provider
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(data)
    target.chmod(0o755)
    dependencies = "\n".join(
        f"{entry['repository']}:{entry['tag']}" for entry in expected_dependencies(provider)
    )
    completed = subprocess.run(
        [sys.executable, "-I", "-B", str(script.resolve())],
        cwd=directory,
        env={
            "DEPENDENCIES": dependencies,
            "BINARY": f"target/release/{provider}",
            "MODEL": "",
            "DOCS_DIR": docs_dir or "",
        },
        capture_output=True,
        text=True,
    )
    if completed.returncode != 0:
        raise ValueError(
            f"{provider}: registry staging failed: "
            + (completed.stderr.strip() or completed.stdout.strip())
        )
    dist = directory / "dist"
    if not (dist / MANIFEST).is_file():
        raise ValueError(f"{provider}: registry staging produced no manifest")
    manifest, _ = load_provider_package(dist, provider, expected_version=package["version"])
    if manifest["plugins"][0].get("docsDir") != docs_dir:
        raise ValueError(f"{provider}: registry staging did not preserve docsDir")
    return dist


def run_provider_offline(
    provider: str,
    binary: Path,
    settings: dict,
    projected: Path,
    *,
    expected_file: str,
    expected_grep: str,
    timeout: int = 120,
) -> dict:
    spec = PROVIDERS[provider]
    allowed_names = {provider, f"{provider}-{TARGET}"}
    if binary.name not in allowed_names:
        raise ValueError(
            f"{provider}: standalone fixture must execute a provider binary, got {binary.name}"
        )
    read_executable(binary, provider=provider)
    if projected.is_symlink() or not projected.is_file():
        raise ValueError(f"{provider}: missing projected fixture model")
    expected = Path(expected_file)
    if expected.is_absolute() or ".." in expected.parts:
        raise ValueError(f"{provider}: unsafe expected output path")
    with tempfile.TemporaryDirectory(prefix=f"{provider}-fixture-") as tmp:
        root = Path(tmp)
        project = root / "project"
        project.mkdir()
        settings_path = project / "settings.json"
        settings_path.write_bytes(json_bytes(settings))
        output = root / "output"
        output.mkdir()
        completed = subprocess.run(
            [
                str(binary.resolve()),
                "--settings",
                str(settings_path.resolve()),
                "--output",
                str(output.resolve()),
            ],
            cwd=project,
            env={},
            input=projected.read_bytes(),
            capture_output=True,
            timeout=timeout,
        )
        if completed.returncode != 0:
            raise ValueError(
                f"{provider}: offline generation failed with exit {completed.returncode}: "
                + (
                    completed.stderr.decode("utf-8", errors="replace").strip()
                    or completed.stdout.decode("utf-8", errors="replace").strip()
                )
            )
        files = sorted(
            path.relative_to(output).as_posix()
            for path in output.rglob("*")
            if path.is_file()
        )
        if not files:
            raise ValueError(f"{provider}: offline generation produced no files")
        result = output / expected
        if result.is_symlink() or not result.is_file():
            raise ValueError(f"{provider}: offline generation did not create {expected_file}")
        if expected_grep.encode("utf-8") not in result.read_bytes():
            raise ValueError(
                f"{provider}: {expected_file} does not contain expected output: {expected_grep}"
            )
        return {
            "provider": provider,
            "binary": str(binary),
            "files": files,
            "expected_file": expected_file,
            "expected_grep": expected_grep,
            "fixture_output": spec["fixture_output"],
        }


def run_fixtures(
    http_package: Path,
    sql_package: Path,
    providers: dict[str, dict],
    *,
    version: str = MODEL_VERSION,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
    verify_only: bool = False,
    projection_dir: Path | None = None,
    root: Path = ROOT,
) -> dict:
    """Validate packages, provider metadata and offline provider execution."""
    validate_version(version)
    if not providers or any(name not in PROVIDERS for name in providers):
        raise ValueError("provide at least one known standalone provider")
    http_manifest = verify_feature_package(
        http_package,
        "http",
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    sql_manifest = verify_feature_package(
        sql_package,
        "sql",
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    package_manifests = {"http": http_manifest, "sql": sql_manifest}
    prepared = {}
    for name in PROVIDERS:
        if name not in providers:
            continue
        entry = providers[name]
        checkout = Path(entry["checkout"]) if entry.get("checkout") is not None else None
        supplied_binary = Path(entry["binary"]) if entry.get("binary") is not None else None
        cargo = None
        workflow_dependencies = None
        if checkout is not None:
            checked = verify_provider_checkout(checkout, name)
            cargo = checked["cargo"]
            workflow_dependencies = checked["workflow_dependencies"]
        expected_version = cargo["version"] if cargo is not None else entry.get("version")
        if entry.get("package") is not None:
            manifest, binary = load_provider_package(
                Path(entry["package"]),
                name,
                expected_version=expected_version,
                binary_path=supplied_binary,
            )
        elif entry.get("manifest") is not None:
            binary = supplied_binary
            if binary is None:
                raise ValueError(f"{name}: provide a binary for the injected manifest")
            manifest = validate_release_manifest(
                entry["manifest"],
                name,
                expected_version=expected_version,
                binary_path=binary,
            )
        else:
            raise ValueError(f"{name}: provide a staged provider package or manifest")
        if cargo is not None and manifest["version"] != cargo["version"]:
            raise ValueError(
                f"{name}: manifest version {manifest['version']} differs from Cargo.toml {cargo['version']}"
            )
        if workflow_dependencies is not None and manifest["dependencies"] != workflow_dependencies:
            raise ValueError(f"{name}: manifest dependencies differ from release workflow")
        graph = verify_dependency_graph(name, manifest, package_manifests)
        prepared[name] = {
            "manifest": manifest,
            "binary": binary,
            "graph": graph,
        }
    if verify_only:
        return {"version": version, "packages": package_manifests, "providers": prepared}
    features = {PROVIDERS[name]["feature"] for name in prepared}
    with tempfile.TemporaryDirectory(prefix="provider-fixtures-") as tmp:
        destination_root = Path(projection_dir) if projection_dir is not None else Path(tmp)
        destination_root.mkdir(parents=True, exist_ok=True)
        projections = {}
        for feature in ("http", "sql"):
            if feature not in features:
                continue
            package = http_package if feature == "http" else sql_package
            destination = destination_root / f"{feature}.json"
            project_feature_model(
                feature,
                package,
                destination,
                version=version,
                canonical_dir=canonical_dir,
                verify_canonical=verify_canonical,
                root=root,
            )
            projections[feature] = destination
        for name, state in prepared.items():
            spec = PROVIDERS[name]
            result = run_provider_offline(
                name,
                state["binary"],
                spec["fixture_settings"],
                projections[spec["feature"]],
                expected_file=spec["fixture_output"],
                expected_grep=spec["fixture_grep"],
            )
            state["files"] = result["files"]
        return {"version": version, "packages": package_manifests, "providers": prepared}


def parse_named_values(items: list[str], label: str) -> dict[str, str]:
    mapping = {}
    for item in items:
        if "=" not in item:
            raise ValueError(f"{label} must be NAME=PATH: {item!r}")
        name, _, value = item.partition("=")
        if name not in PROVIDERS:
            raise ValueError(f"unknown provider name in {label}: {name!r}")
        if name in mapping:
            raise ValueError(f"duplicate provider name in {label}: {name}")
        if not value:
            raise ValueError(f"empty path in {label} for {name}")
        mapping[name] = value
    return mapping


def parse_named_paths(items: list[str], label: str) -> dict[str, Path]:
    return {name: Path(value) for name, value in parse_named_values(items, label).items()}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--http-package", type=Path)
    parser.add_argument("--sql-package", type=Path)
    parser.add_argument("--http-core-checkout", type=Path)
    parser.add_argument("--sql-core-checkout", type=Path)
    parser.add_argument("--provider-checkout", action="append", default=[], metavar="NAME=DIR")
    parser.add_argument("--provider-binary", action="append", default=[], metavar="NAME=PATH")
    parser.add_argument("--provider-package", action="append", default=[], metavar="NAME=DIR")
    parser.add_argument(
        "--provider-docs-dir", action="append", default=[], metavar="NAME=DIR",
        help="Declare a repository-relative docsDir when staging a provider checkout.",
    )
    parser.add_argument(
        "--stage-script",
        type=Path,
        help="Optional rusty-smithy-registry-impl scripts/stage.py used to stage provider manifests.",
    )
    parser.add_argument("--version", default=MODEL_VERSION)
    parser.add_argument("--canonical-dir", type=Path)
    parser.add_argument("--no-canonical-check", action="store_true")
    parser.add_argument("--projection-dir", type=Path)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args(argv)
    try:
        version = validate_version(args.version)
        if args.http_package is not None and args.http_core_checkout is not None:
            raise ValueError("supply either --http-package or --http-core-checkout, not both")
        if args.sql_package is not None and args.sql_core_checkout is not None:
            raise ValueError("supply either --sql-package or --sql-core-checkout, not both")
        checkouts = parse_named_paths(args.provider_checkout, "--provider-checkout")
        binaries = parse_named_paths(args.provider_binary, "--provider-binary")
        packages = parse_named_paths(args.provider_package, "--provider-package")
        docs_dirs = parse_named_values(args.provider_docs_dir, "--provider-docs-dir")
        for name in docs_dirs:
            if name not in checkouts or name in packages:
                raise ValueError(f"{name}: --provider-docs-dir requires staging a provider checkout")
        if args.stage_script is not None and not checkouts:
            raise ValueError("--stage-script requires at least one --provider-checkout")
        selected = sorted(set(checkouts) | set(binaries) | set(packages))
        if not selected:
            raise ValueError(
                "provide at least one --provider-checkout, --provider-binary or --provider-package"
            )
        with tempfile.TemporaryDirectory(prefix="provider-package-checkouts-") as tmp:
            root = Path(tmp)
            if args.http_package is not None:
                http_package = args.http_package
            elif args.http_core_checkout is not None:
                http_package = stage_feature_package_from_checkout(
                    args.http_core_checkout, root / "http"
                )
            else:
                http_package = model_packages.stage_package(
                    root / "http",
                    "http",
                    version=version,
                    canonical_dir=args.canonical_dir,
                )
            if args.sql_package is not None:
                sql_package = args.sql_package
            elif args.sql_core_checkout is not None:
                sql_package = stage_feature_package_from_checkout(
                    args.sql_core_checkout, root / "sql"
                )
            else:
                sql_package = model_packages.stage_package(
                    root / "sql",
                    "sql",
                    version=version,
                    canonical_dir=args.canonical_dir,
                )
            providers = {}
            for name in selected:
                entry = {}
                checkout = checkouts.get(name)
                binary = binaries.get(name)
                package = packages.get(name)
                if checkout is not None:
                    entry["checkout"] = checkout
                if binary is not None:
                    entry["binary"] = binary
                if package is not None:
                    entry["package"] = package
                elif checkout is not None:
                    if args.stage_script is not None:
                        entry["package"] = stage_with_registry_script(
                            args.stage_script,
                            checkout,
                            name,
                            root / f"staged-{name}",
                            binary=binary,
                            docs_dir=docs_dirs.get(name),
                        )
                    else:
                        entry["package"] = stage_package_equivalent(
                            root / f"staged-{name}",
                            checkout,
                            name,
                            binary=binary,
                            docs_dir=docs_dirs.get(name),
                        )
                elif binary is not None:
                    raise ValueError(
                        f"{name}: --provider-binary requires --provider-checkout or --provider-package"
                    )
                providers[name] = entry
            result = run_fixtures(
                http_package,
                sql_package,
                providers,
                version=version,
                canonical_dir=args.canonical_dir,
                verify_canonical=not args.no_canonical_check,
                verify_only=args.verify_only,
                projection_dir=args.projection_dir,
            )
        mode = "Verified metadata for" if args.verify_only else "Verified offline generation for"
        for name, state in result["providers"].items():
            graph = state["graph"]
            files = len(state.get("files", ()))
            print(
                f"{mode} {name}: dependencies="
                + ",".join(
                    f"{entry['repository']}:{entry['tag']}"
                    for entry in graph["dependencies"]
                )
                + f", packages={','.join(graph['packages'])}, files={files}"
            )
        return 0
    except (
        OSError,
        ValueError,
        tomllib.TOMLDecodeError,
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
    ) as error:
        raise SystemExit(f"Could not verify provider packages: {error}") from error


if __name__ == "__main__":
    sys.exit(main())
