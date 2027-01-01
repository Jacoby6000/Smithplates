#!/usr/bin/env python3
"""Load feature-core model packages and run provider generation without the aggregate CLI.

Pass explicit staged package directories from smithplates-http-core and
smithplates-sql-core. The fixture verifies each package's inventory, manifest,
schema and canonical models, projects model-package-fixture.smithy through the
pinned Smithy CLI with the staged packages as imports, then runs standalone
provider crates through the model_package_provider example. No aggregate
smithplates executable is built or executed. Helpers also build deterministic
feature-core-style packages from the aggregate mirror and compare package,
mirror and distribution inventory/manifest model entries for parity tests.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
INVENTORY = "smithplates-model-assets.json"
MANIFEST = "smithplates-model-manifest.json"
SCHEMA_VERSION = 1
VERSION_PATTERN = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
SHA256_PATTERN = re.compile(r"^[a-f0-9]{64}$")
SAFE_MODEL_PATTERN = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.+-]*\.smithy$")
SHAPE_KEYWORDS = (
    "structure", "string", "integer", "long", "float", "double",
    "bigInteger", "bigDecimal", "boolean", "blob", "timestamp", "list",
    "map", "set", "enum", "union", "service", "resource", "operation",
    "intEnum",
)
PRELUDE_SHAPES = {
    "String", "Integer", "Long", "Float", "Double", "BigInteger", "BigDecimal",
    "Boolean", "Blob", "Timestamp", "Document", "Unit", "PrimitiveBoolean",
    "PrimitiveByte", "PrimitiveShort", "PrimitiveInteger", "PrimitiveLong",
    "PrimitiveFloat", "PrimitiveDouble", "trait", "documentation",
    "authDefinition", "length", "pattern", "range", "required", "uniqueItems",
    "http", "httpError", "httpHeader", "httpLabel", "httpQuery",
    "httpQueryParams", "httpPrefixHeaders", "httpPayload", "httpResponseCode",
    "tags", "readonly", "default", "jsonName", "error", "mediaType",
    "streaming", "nestedProperties", "deprecated", "sensitive",
    "timestampFormat", "private", "internal", "mixin", "resourceIdentifier",
    "notProperty", "property", "idRef", "since", "title", "references",
    "paginated",
}
PRELUDE_TRAITS = PRELUDE_SHAPES - {
    "String", "Integer", "Long", "Float", "Double", "BigInteger", "BigDecimal",
    "Boolean", "Blob", "Timestamp", "Document", "Unit", "PrimitiveBoolean",
    "PrimitiveByte", "PrimitiveShort", "PrimitiveInteger", "PrimitiveLong",
    "PrimitiveFloat", "PrimitiveDouble",
}
FEATURES = {
    "http": {
        "name": "smithplates-http-models",
        "namespace": "smithplates.codegen.http",
        "models": (
            "smithplates.codegen.http.client-bindings.smithy",
            "smithplates.codegen.http.model-policies.smithy",
            "smithplates.codegen.http.smithy",
        ),
        "required": {
            "smithplates.codegen.http.client-bindings.smithy": {
                "jsonRoot", "multipartFile", "emptySuccess", "omitUnset",
            },
            "smithplates.codegen.http.model-policies.smithy": {
                "modelPolicy", "UnknownFieldPolicy", "explicitNull",
            },
            "smithplates.codegen.http.smithy": {
                "HttpSerializationFormat", "httpService", "httpCookieAuth",
                "websocket", "signedBy", "httpStaticHeader", "httpProblem",
                "optionalRouteGroups", "nativeResponses",
            },
        },
    },
    "sql": {
        "name": "smithplates-sql-models",
        "namespace": "smithplates.codegen.sql",
        "models": (
            "smithplates.codegen.sql.service.smithy",
            "smithplates.codegen.sql.smithy",
        ),
        "required": {
            "smithplates.codegen.sql.service.smithy": {
                "DerivedStruct", "SqlAggregateFunction", "SqlComparisonOperator",
                "SqlJoinType", "SqlSortDirection", "sqlDeriveDelete",
                "sqlDeriveInsert", "sqlDeriveSelect", "sqlDeriveSelectCondition",
                "sqlDeriveSelectConditionList", "sqlDeriveSelectFrom",
                "sqlDeriveSelectGroupByList", "sqlDeriveSelectOne",
                "sqlDeriveSelectOrderBy", "sqlDeriveSelectOrderByList",
                "sqlDeriveSelectProjection", "sqlDeriveSelectProjectionList",
                "sqlDeriveUpdate", "sqlSelectJoin", "sqlSelectJoinList",
                "sqlService", "sqlUpdate",
            },
            "smithplates.codegen.sql.smithy": {
                "SqlMigrationAction", "SqlMigrationTables", "sqlAutoIncrement",
                "sqlAutoUuid", "sqlColumn", "sqlColumnIndex",
                "sqlCreatedTimestamp", "sqlForeignKey", "sqlIndex", "sqlJson",
                "sqlManualMigration", "sqlPrimaryKey", "sqlTable",
                "sqlUniqueIndex", "sqlUpdatedTimestamp", "sqlUuid", "sqlVarchar",
            },
        },
    },
}
FIXTURE_MODEL = ROOT / "scripts/distribution/model-package-fixture.smithy"
MODEL_ORDER = tuple(
    name for feature in ("http", "sql") for name in FEATURES[feature]["models"]
)
DISTRIBUTION_INVENTORY = "smithplates-assets.json"
DISTRIBUTION_MANIFEST = "rusty-smithy.json"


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


def json_bytes(document: dict) -> bytes:
    return (json.dumps(document, indent=2, sort_keys=True) + "\n").encode("utf-8")


def integrity(data: bytes) -> dict:
    return {"sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}


def validate_version(version: object) -> str:
    if not isinstance(version, str) or not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"invalid release version: {version!r}")
    return version


def repo_version(root: Path = ROOT) -> str:
    versions = []
    for relative in ("rust/generator/Cargo.toml", "rust/traits/Cargo.toml"):
        manifest = tomllib.loads((root / relative).read_text(encoding="utf-8"))
        versions.append(
            validate_version(manifest.get("package", {}).get("version"))
        )
    if len(set(versions)) != 1:
        raise ValueError(
            "aggregate generator and traits package versions differ: "
            + ", ".join(versions)
        )
    return versions[0]


def validate_model_name(name: object) -> str:
    if (
        not isinstance(name, str)
        or not SAFE_MODEL_PATTERN.fullmatch(name)
        or Path(name).name != name
        or "/" in name
        or "\\" in name
    ):
        raise ValueError(f"unsafe or non-canonical model asset name: {name!r}")
    return name


def strip_comments(text: str) -> str:
    out = []
    i = 0
    size = len(text)
    while i < size:
        char = text[i]
        if char == "/" and i + 1 < size and text[i + 1] == "/":
            while i < size and text[i] != "\n":
                i += 1
            continue
        if char == "/" and i + 1 < size and text[i + 1] == "*":
            i += 2
            while i + 1 < size and not (text[i] == "*" and text[i + 1] == "/"):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            if i + 1 >= size:
                raise ValueError("unterminated block comment")
            i += 2
            continue
        if text.startswith('"""', i):
            out.append('"""')
            i += 3
            while i < size:
                if text.startswith('"""', i):
                    out.append('"""')
                    i += 3
                    break
                out.append(text[i])
                if text[i] == "\\" and i + 1 < size:
                    i += 1
                    out.append(text[i])
                i += 1
            else:
                raise ValueError("unterminated text block")
            continue
        if char == '"':
            out.append('"')
            i += 1
            while i < size and text[i] != '"':
                out.append(text[i])
                if text[i] == "\\" and i + 1 < size:
                    i += 1
                    out.append(text[i])
                i += 1
            if i >= size:
                raise ValueError("unterminated string")
            out.append('"')
            i += 1
            continue
        out.append(char)
        i += 1
    return "".join(out)


def mask_multiline_strings(text: str) -> str:
    out = []
    i = 0
    size = len(text)
    while i < size:
        if text.startswith('"""', i):
            out.append('"""')
            i += 3
            while i < size:
                if text.startswith('"""', i):
                    out.append('"""')
                    i += 3
                    break
                out.append("\n" if text[i] == "\n" else " ")
                if text[i] == "\\" and i + 1 < size:
                    i += 1
                    out.append("\n" if text[i] == "\n" else " ")
                i += 1
            else:
                raise ValueError("unterminated text block")
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


def clean_source(text: str) -> str:
    out = []
    i = 0
    size = len(text)
    while i < size:
        char = text[i]
        if char == "/" and i + 1 < size and text[i + 1] == "/":
            while i < size and text[i] != "\n":
                i += 1
            continue
        if char == "/" and i + 1 < size and text[i + 1] == "*":
            i += 2
            while i + 1 < size and not (text[i] == "*" and text[i + 1] == "/"):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            if i + 1 >= size:
                raise ValueError("unterminated block comment")
            i += 2
            continue
        if text.startswith('"""', i):
            i += 3
            while i + 1 < size and not text.startswith('"""', i):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            if i + 1 >= size:
                raise ValueError("unterminated text block")
            i += 3
            out.append('""')
            continue
        if char == '"':
            i += 1
            while i < size and text[i] != '"':
                if text[i] == "\\":
                    i += 1
                if i < size and text[i] == "\n":
                    out.append("\n")
                i += 1
            if i >= size:
                raise ValueError("unterminated string")
            i += 1
            out.append('""')
            continue
        out.append(char)
        i += 1
    return "".join(out)


def validate_models(feature: str, models: dict[str, bytes]) -> None:
    """Best-effort structural precheck; Smithy CLI projection is authoritative."""
    spec = FEATURES[feature]
    expected_models = spec["models"]
    namespace = spec["namespace"]
    if set(models) != set(expected_models) or len(models) != len(expected_models):
        raise ValueError("expected exactly the canonical model set")
    shape_ids: dict[str, str] = {}
    parsed: dict[str, tuple[set[str], set[str], set[str]]] = {}
    for name in expected_models:
        validate_model_name(name)
        raw = models[name]
        if not isinstance(raw, bytes):
            raise ValueError(f"{name}: model content must be bytes")
        try:
            text = raw.decode("utf-8")
        except UnicodeDecodeError as error:
            raise ValueError(f"{name}: not UTF-8") from error
        if "\r" in text or "\0" in text:
            raise ValueError(f"{name}: expected LF text without NUL bytes")
        header_text = mask_multiline_strings(strip_comments(text))
        if re.findall(r'(?m)^\$version\s*:\s*"([^"]+)"\s*$', header_text) != ["2.0"]:
            raise ValueError(f'{name}: expected one Smithy $version: "2.0"')
        if re.findall(r"(?m)^namespace\s+([A-Za-z0-9_.]+)\s*$", header_text) != [namespace]:
            raise ValueError(f"{name}: expected one namespace {namespace}")
        uses: set[str] = set()
        for used_namespace, shape in re.findall(
            r"(?m)^use\s+([A-Za-z0-9_.]+)#([A-Za-z_][A-Za-z0-9_]*)\s*$", header_text
        ):
            target = f"{used_namespace}#{shape}"
            if target in uses:
                raise ValueError(f"{name}: duplicate use {target}")
            if used_namespace == "smithy.api" and shape not in PRELUDE_SHAPES:
                raise ValueError(f"{name}: unknown smithy.api import {target}")
            uses.add(target)
        code = clean_source(header_text)
        stack = []
        pairs = {")": "(", "]": "[", "}": "{"}
        depth_at = [0] * len(code)
        for index, char in enumerate(code):
            if char in "([{":
                depth_at[index] = len(stack)
                stack.append(char)
            elif char in ")]}":
                if not stack or stack.pop() != pairs[char]:
                    raise ValueError(f"{name}: unmatched {char}")
                depth_at[index] = len(stack)
            else:
                depth_at[index] = len(stack)
        if stack:
            raise ValueError(f"{name}: unclosed delimiter")
        shapes = set()
        for match in re.finditer(
            r"\b(" + "|".join(SHAPE_KEYWORDS) + r")\s+([A-Za-z_][A-Za-z0-9_]*)\b",
            code,
        ):
            if depth_at[match.start()] != 0:
                continue
            shape = match.group(2)
            shape_id = f"{namespace}#{shape}"
            if shape_id in shape_ids:
                raise ValueError(f"duplicate shape {shape_id} in {name} and {shape_ids[shape_id]}")
            shape_ids[shape_id] = name
            shapes.add(shape)
        missing = spec["required"][name] - shapes
        if missing:
            raise ValueError(f"{name}: missing canonical shapes: {', '.join(sorted(missing))}")
        traits = set()
        for match in re.finditer(
            r"@\s*(?:(?P<ns>[A-Za-z0-9_.]+)#)?(?P<name>[A-Za-z_][A-Za-z0-9_]*)", code
        ):
            trait_namespace = match.group("ns")
            trait = match.group("name")
            if trait_namespace is not None and trait_namespace != namespace:
                if trait_namespace == "smithy.api":
                    if trait not in PRELUDE_TRAITS:
                        raise ValueError(f"{name}: unknown trait @{trait_namespace}#{trait}")
                else:
                    raise ValueError(
                        f"{name}: unresolved trait namespace @{trait_namespace}#{trait}"
                    )
            traits.add(trait)
        parsed[name] = (uses, shapes, traits)
    all_shapes = set().union(*(shapes for _, shapes, _ in parsed.values()))
    all_traits = set().union(*(traits for _, _, traits in parsed.values()))
    for name, (uses, _, _) in parsed.items():
        for target in uses:
            used_namespace, shape = target.split("#", 1)
            if used_namespace == "smithy.api":
                continue
            if used_namespace != namespace or shape not in all_shapes:
                raise ValueError(f"{name}: unresolved import {target}")
    for trait in all_traits:
        if trait not in all_shapes and trait not in PRELUDE_TRAITS:
            raise ValueError(f"unresolved applied trait @{trait}")


def validate_inventory(document: object, feature: str, version: str) -> dict:
    spec = FEATURES[feature]
    if not isinstance(document, dict):
        raise ValueError(f"{INVENTORY}: expected a JSON object")
    if set(document) != {"schemaVersion", "feature", "version", "assets"}:
        raise ValueError(f"{INVENTORY}: expected only schemaVersion, feature, version and assets")
    if type(document["schemaVersion"]) is not int or document["schemaVersion"] != SCHEMA_VERSION:
        raise ValueError(f"{INVENTORY}: unsupported schemaVersion")
    if document["feature"] != feature:
        raise ValueError(f"{INVENTORY}: expected feature {feature}")
    released = validate_version(document["version"])
    if released != version:
        raise ValueError(f"{INVENTORY}: expected version {version}, got {released}")
    assets = document["assets"]
    if not isinstance(assets, dict) or list(assets) != list(spec["models"]):
        raise ValueError(f"{INVENTORY}: unexpected or missing assets")
    for name in spec["models"]:
        validate_model_name(name)
        entry = assets[name]
        if not isinstance(entry, dict) or set(entry) != {"sha256", "size"}:
            raise ValueError(f"{INVENTORY}: invalid asset entry for {name}")
        if (
            type(entry["size"]) is not int
            or entry["size"] < 0
            or not isinstance(entry["sha256"], str)
            or not SHA256_PATTERN.fullmatch(entry["sha256"])
        ):
            raise ValueError(f"{INVENTORY}: invalid size or SHA-256 for {name}")
    return document


def validate_manifest(document: object, feature: str, version: str) -> dict:
    spec = FEATURES[feature]
    if not isinstance(document, dict):
        raise ValueError(f"{MANIFEST}: expected a JSON object")
    if set(document) != {"schemaVersion", "name", "feature", "version", "models"}:
        raise ValueError(f"{MANIFEST}: unexpected or missing manifest fields")
    if type(document["schemaVersion"]) is not int or document["schemaVersion"] != SCHEMA_VERSION:
        raise ValueError(f"{MANIFEST}: unsupported schemaVersion")
    if document["name"] != spec["name"]:
        raise ValueError(f"{MANIFEST}: expected package name {spec['name']}")
    if document["feature"] != feature:
        raise ValueError(f"{MANIFEST}: expected feature {feature}")
    released = validate_version(document["version"])
    if released != version:
        raise ValueError(f"{MANIFEST}: expected version {version}, got {released}")
    entries = document["models"]
    if not isinstance(entries, list) or len(entries) != len(spec["models"]):
        raise ValueError(f"{MANIFEST}: expected exactly the canonical model set")
    seen = []
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != {"asset", "size", "sha256"}:
            raise ValueError(f"{MANIFEST}: invalid model entry")
        name = validate_model_name(entry["asset"])
        if (
            type(entry["size"]) is not int
            or entry["size"] < 0
            or not isinstance(entry["sha256"], str)
            or not SHA256_PATTERN.fullmatch(entry["sha256"])
        ):
            raise ValueError(f"{MANIFEST}: invalid size or SHA-256 for {name}")
        seen.append(name)
    if seen != list(spec["models"]):
        raise ValueError(f"{MANIFEST}: models must be exactly {', '.join(spec['models'])}")
    return document


def default_canonical_dir() -> Path:
    return ROOT / "rust/traits/models"


def load_canonical_models(canonical_dir: Path | None = None) -> dict[str, bytes]:
    canonical = canonical_dir if canonical_dir is not None else default_canonical_dir()
    if canonical.is_symlink() or not canonical.is_dir():
        raise ValueError(f"missing canonical model directory: {canonical}")
    entries = sorted(canonical.iterdir(), key=lambda path: path.name)
    names = [entry.name for entry in entries]
    if names != list(MODEL_ORDER):
        raise ValueError(
            "canonical model directory must contain exactly the five canonical models"
        )
    models = {}
    for entry in entries:
        if entry.is_symlink() or not entry.is_file():
            raise ValueError(f"expected a regular canonical model file: {entry.name}")
        models[entry.name] = entry.read_bytes()
    return models


def verify_package(
    directory: Path,
    feature: str,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
) -> dict:
    spec = FEATURES[feature]
    models = spec["models"]
    expected_version = validate_version(
        version if version is not None else repo_version()
    )
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError(f"expected a {feature} package directory: {directory}")
    expected_files = {*models, INVENTORY, MANIFEST}
    entries = sorted(directory.iterdir(), key=lambda path: path.name)
    names = [entry.name for entry in entries]
    if set(names) != expected_files or len(names) != len(expected_files):
        raise ValueError(f"{feature} package has unexpected or missing files")
    for entry in entries:
        if entry.is_symlink() or not entry.is_file():
            raise ValueError(f"expected a regular package file: {entry.name}")
    inventory_path = directory / INVENTORY
    manifest_path = directory / MANIFEST
    inventory = validate_inventory(
        read_json(inventory_path), feature, expected_version
    )
    manifest = validate_manifest(
        read_json(manifest_path), feature, expected_version
    )
    if inventory_path.read_bytes() != json_bytes(inventory):
        raise ValueError(f"{INVENTORY}: not in canonical JSON form")
    if manifest_path.read_bytes() != json_bytes(manifest):
        raise ValueError(f"{MANIFEST}: not in canonical JSON form")
    by_name = {entry["asset"]: entry for entry in manifest["models"]}
    loaded = {}
    for name in models:
        data = (directory / name).read_bytes()
        entry = inventory["assets"][name]
        manifest_entry = by_name[name]
        if integrity(data) != entry or entry != {
            "sha256": manifest_entry["sha256"],
            "size": manifest_entry["size"],
        }:
            raise ValueError(f"wrong SHA-256 or byte size: {name}")
        loaded[name] = data
    validate_models(feature, loaded)
    if verify_canonical:
        canonical_models = load_canonical_models(canonical_dir)
        for name in models:
            if loaded[name] != canonical_models[name]:
                raise ValueError(f"{name}: asset differs from canonical model bytes")
    return manifest


def load_packages(
    http_package: Path,
    sql_package: Path,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
) -> dict[str, bytes]:
    expected_version = validate_version(
        version if version is not None else repo_version()
    )
    http = verify_package(
        http_package,
        "http",
        version=expected_version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    sql = verify_package(
        sql_package,
        "sql",
        version=expected_version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    if http["version"] != sql["version"]:
        raise ValueError(
            f"HTTP and SQL model package versions differ: {http['version']} != {sql['version']}"
        )
    models = {}
    for directory, names in (
        (http_package, FEATURES["http"]["models"]),
        (sql_package, FEATURES["sql"]["models"]),
    ):
        for name in names:
            models[name] = (directory / name).read_bytes()
    if len(models) != 5:
        raise ValueError("expected all five HTTP and SQL trait models")
    return models


def package_files(
    feature: str,
    version: str,
    models: dict[str, bytes],
) -> dict[str, bytes]:
    spec = FEATURES[feature]
    expected_version = validate_version(version)
    if set(models) != set(spec["models"]) or len(models) != len(spec["models"]):
        raise ValueError("expected exactly the canonical model set")
    normalized = {}
    for name in spec["models"]:
        validate_model_name(name)
        data = models[name]
        if isinstance(data, str):
            data = data.encode("utf-8")
        if not isinstance(data, bytes):
            raise ValueError(f"{name}: model content must be bytes")
        normalized[name] = data
    validate_models(feature, normalized)
    assets = {name: integrity(normalized[name]) for name in spec["models"]}
    inventory = validate_inventory(
        {
            "schemaVersion": SCHEMA_VERSION,
            "feature": feature,
            "version": expected_version,
            "assets": assets,
        },
        feature,
        expected_version,
    )
    manifest = validate_manifest(
        {
            "schemaVersion": SCHEMA_VERSION,
            "name": spec["name"],
            "feature": feature,
            "version": expected_version,
            "models": [
                {"asset": name, **assets[name]} for name in spec["models"]
            ],
        },
        feature,
        expected_version,
    )
    files = {name: normalized[name] for name in spec["models"]}
    files[INVENTORY] = json_bytes(inventory)
    files[MANIFEST] = json_bytes(manifest)
    return files


def stage_package(
    directory: Path,
    feature: str,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
    models: dict[str, bytes] | None = None,
) -> Path:
    """Build a deterministic feature-core-style package from canonical bytes."""
    expected_version = validate_version(
        version if version is not None else repo_version()
    )
    spec = FEATURES[feature]
    if models is None:
        mirror = load_canonical_models(canonical_dir)
        source = {name: mirror[name] for name in spec["models"]}
    else:
        source = models
    files = package_files(feature, expected_version, source)
    if directory.is_symlink() or (directory.exists() and not directory.is_dir()):
        raise ValueError(f"expected an output directory: {directory}")
    if directory.exists() and any(directory.iterdir()):
        raise ValueError(f"package directory is not empty: {directory}")
    directory.mkdir(parents=True, exist_ok=True)
    for name in sorted(files):
        path = directory / name
        path.write_bytes(files[name])
        path.chmod(0o644)
        os.utime(path, (0, 0))
    os.utime(directory, (0, 0))
    verify_package(
        directory,
        feature,
        version=expected_version,
        verify_canonical=False,
    )
    return directory


def verify_packages_against_mirror(
    http_package: Path,
    sql_package: Path,
    *,
    canonical_dir: Path | None = None,
    version: str | None = None,
) -> dict:
    """Require HTTP and SQL packages to match the aggregate model mirror."""
    expected_version = validate_version(
        version if version is not None else repo_version()
    )
    mirror = load_canonical_models(canonical_dir)
    manifests = {}
    for feature, directory in (("http", http_package), ("sql", sql_package)):
        manifests[feature] = verify_package(
            directory,
            feature,
            version=expected_version,
            verify_canonical=False,
        )
        expected_names = list(FEATURES[feature]["models"])
        manifest_names = [
            entry["asset"] for entry in manifests[feature]["models"]
        ]
        if manifest_names != expected_names:
            raise ValueError(
                f"{feature} package model order differs from the feature-core order"
            )
        inventory = read_json(directory / INVENTORY)
        for entry in manifests[feature]["models"]:
            name = entry["asset"]
            data = (directory / name).read_bytes()
            expected_integrity = integrity(mirror[name])
            if data != mirror[name]:
                raise ValueError(
                    f"{name}: package asset differs from aggregate mirror bytes"
                )
            if (
                entry["size"] != expected_integrity["size"]
                or entry["sha256"] != expected_integrity["sha256"]
                or inventory["assets"][name] != expected_integrity
            ):
                raise ValueError(
                    f"{name}: package metadata differs from aggregate mirror"
                )
    combined = [
        entry["asset"]
        for feature in ("http", "sql")
        for entry in manifests[feature]["models"]
    ]
    if combined != list(MODEL_ORDER):
        raise ValueError(
            "HTTP and SQL model packages do not cover the canonical model order"
        )
    entries = [
        {"asset": name, **integrity(mirror[name])} for name in MODEL_ORDER
    ]
    return {
        "version": expected_version,
        "entries": entries,
        "models": {name: mirror[name] for name in MODEL_ORDER},
    }


def verify_distribution_models(
    directory: Path,
    http_package: Path,
    sql_package: Path,
    *,
    canonical_dir: Path | None = None,
    version: str | None = None,
    target: str | None = None,
    require_manifest: bool = True,
) -> dict:
    """Compare generated distribution model assets and metadata with packages."""
    parity = verify_packages_against_mirror(
        http_package,
        sql_package,
        canonical_dir=canonical_dir,
        version=version,
    )
    expected_version = parity["version"]
    entries = parity["entries"]
    expected_names = [entry["asset"] for entry in entries]
    by_name = {entry["asset"]: entry for entry in entries}
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError(f"expected a distribution directory: {directory}")
    inventory = read_json(directory / DISTRIBUTION_INVENTORY)
    if validate_version(inventory.get("version")) != expected_version:
        raise ValueError(
            f"{DISTRIBUTION_INVENTORY}: expected version {expected_version}, "
            f"got {inventory.get('version')!r}"
        )
    if target is not None and inventory.get("target") != target:
        raise ValueError(
            f"{DISTRIBUTION_INVENTORY}: expected target {target}, "
            f"got {inventory.get('target')!r}"
        )
    assets = inventory.get("assets")
    if not isinstance(assets, dict):
        raise ValueError(f"{DISTRIBUTION_INVENTORY}: missing assets")
    model_keys = [name for name in assets if name.endswith(".smithy")]
    if model_keys != expected_names:
        raise ValueError(
            f"{DISTRIBUTION_INVENTORY}: unexpected, missing or reordered model assets"
        )
    for name in expected_names:
        entry = assets[name]
        expected = by_name[name]
        if (
            not isinstance(entry, dict)
            or set(entry) != {"sha256", "size"}
            or type(entry["size"]) is not int
            or entry["size"] != expected["size"]
            or not isinstance(entry["sha256"], str)
            or entry["sha256"] != expected["sha256"]
        ):
            raise ValueError(
                f"{DISTRIBUTION_INVENTORY}: wrong SHA-256 or byte size: {name}"
            )
    manifest_path = directory / DISTRIBUTION_MANIFEST
    manifest = None
    if manifest_path.is_symlink() or manifest_path.exists():
        manifest = read_json(manifest_path)
    elif require_manifest:
        raise ValueError(f"missing distribution manifest: {DISTRIBUTION_MANIFEST}")
    if manifest is not None:
        if (
            type(manifest.get("schemaVersion")) is not int
            or manifest.get("schemaVersion") != SCHEMA_VERSION
        ):
            raise ValueError(
                f"{DISTRIBUTION_MANIFEST}: unsupported schemaVersion"
            )
        if validate_version(manifest.get("version")) != expected_version:
            raise ValueError(
                f"{DISTRIBUTION_MANIFEST}: expected version {expected_version}, "
                f"got {manifest.get('version')!r}"
            )
        models = manifest.get("models")
        if not isinstance(models, list) or len(models) != len(expected_names):
            raise ValueError(
                f"{DISTRIBUTION_MANIFEST}: expected exactly the canonical model set"
            )
        seen = []
        for item in models:
            if not isinstance(item, dict) or set(item) != {"asset", "sha256"}:
                raise ValueError(f"{DISTRIBUTION_MANIFEST}: invalid model entry")
            name = validate_model_name(item["asset"])
            if (
                not isinstance(item["sha256"], str)
                or not SHA256_PATTERN.fullmatch(item["sha256"])
            ):
                raise ValueError(
                    f"{DISTRIBUTION_MANIFEST}: invalid SHA-256 for {name}"
                )
            seen.append(name)
        if seen != expected_names:
            raise ValueError(
                f"{DISTRIBUTION_MANIFEST}: models must be exactly "
                + ", ".join(expected_names)
            )
        for item in models:
            if item["sha256"] != by_name[item["asset"]]["sha256"]:
                raise ValueError(
                    f"{DISTRIBUTION_MANIFEST}: SHA-256 differs from canonical "
                    f"package: {item['asset']}"
                )
    on_disk = sorted(
        path.name for path in directory.iterdir() if path.name.endswith(".smithy")
    )
    if on_disk != expected_names:
        raise ValueError(
            "distribution has unexpected, missing or reordered model files"
        )
    for entry in entries:
        name = entry["asset"]
        path = directory / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"expected a regular distribution model file: {name}")
        data = path.read_bytes()
        if data != parity["models"][name]:
            raise ValueError(
                f"{name}: distribution model differs from canonical package bytes"
            )
        if integrity(data) != {
            "sha256": entry["sha256"],
            "size": entry["size"],
        }:
            raise ValueError(f"{name}: wrong SHA-256 or byte size")
    return {
        "version": expected_version,
        "entries": entries,
        "inventory": inventory,
        "manifest": manifest,
    }


def resolve_smithy(root: Path = ROOT) -> list[str]:
    version = (root / "scripts/lib/smithy-version").read_text(encoding="utf-8").strip()
    configured = os.environ.get("SMITHY_BIN")
    command = None
    if configured:
        if "/" in configured and not os.path.isabs(configured):
            configured = str(root / configured)
        command = [configured]
    else:
        found = shutil.which("smithy")
        if found:
            command = [found]
    if command is None:
        launcher = os.environ.get("COURSIER")
        if not launcher:
            launcher = "cs" if shutil.which("cs") else "coursier"
        if "/" in launcher and not os.path.isabs(launcher):
            launcher = str(root / launcher)
        classpath = subprocess.check_output(
            [
                launcher,
                "fetch",
                "--classpath",
                f"software.amazon.smithy:smithy-cli:{version}",
            ],
            cwd=root,
            text=True,
        ).strip()
        if not classpath:
            raise ValueError("Smithy CLI classpath is empty")
        command = ["java", "-cp", classpath, "software.amazon.smithy.cli.SmithyCli"]
    probe = subprocess.run(
        [*command, "--version"],
        cwd=root,
        capture_output=True,
        text=True,
    )
    if probe.returncode != 0 or probe.stdout.strip() != version:
        raise ValueError(
            f"expected Java Smithy CLI {version}, got "
            f"{probe.stdout.strip() or probe.stderr.strip() or 'no version'}"
        )
    return command


def project_models(
    http_package: Path,
    sql_package: Path,
    destination: Path,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
    model_source: Path = FIXTURE_MODEL,
    root: Path = ROOT,
) -> dict:
    load_packages(
        http_package,
        sql_package,
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )
    if model_source.is_symlink() or not model_source.is_file():
        raise ValueError(f"expected a regular fixture model: {model_source}")
    http_dir = Path(http_package).resolve()
    sql_dir = Path(sql_package).resolve()
    model_paths = [
        *(http_dir / name for name in FEATURES["http"]["models"]),
        *(sql_dir / name for name in FEATURES["sql"]["models"]),
        Path(model_source).resolve(),
    ]
    command = [
        *resolve_smithy(root),
        "ast",
        "--no-config",
        *map(str, model_paths),
    ]
    completed = subprocess.run(
        command, cwd=root, capture_output=True, text=True
    )
    if completed.returncode != 0:
        raise ValueError(
            "Smithy projection failed: "
            + (completed.stderr.strip() or completed.stdout.strip())
        )
    try:
        projected = json.loads(completed.stdout)
    except json.JSONDecodeError as error:
        raise ValueError(f"Smithy projection returned invalid JSON: {error}") from error
    shapes = projected.get("shapes")
    if not isinstance(shapes, dict):
        raise ValueError("Smithy projection has no shapes object")
    for shape_id in (
        "smithplates.codegen.http#httpService",
        "smithplates.codegen.http#modelPolicy",
        "smithplates.codegen.http#jsonRoot",
        "smithplates.codegen.http#omitUnset",
        "smithplates.codegen.sql#sqlService",
        "smithplates.codegen.sql#sqlTable",
        "smithplates.codegen.sql#sqlPrimaryKey",
    ):
        if shape_id not in shapes:
            raise ValueError(f"Smithy projection is missing trait shape {shape_id}")
    expected_traits = {
        "example#Inventory": [
            "smithplates.codegen.http#httpService",
            "smithplates.codegen.sql#sqlService",
        ],
        "example#Read": [
            "smithplates.codegen.http#omitUnset",
        ],
        "example#Item": [
            "smithplates.codegen.http#modelPolicy",
            "smithplates.codegen.sql#sqlTable",
        ],
    }
    for shape_id, trait_ids in expected_traits.items():
        traits = shapes.get(shape_id, {}).get("traits", {})
        for trait_id in trait_ids:
            if trait_id not in traits:
                raise ValueError(f"Smithy projection did not apply {trait_id} to {shape_id}")
    title_traits = (
        shapes.get("example#Item", {})
        .get("members", {})
        .get("title", {})
        .get("traits", {})
    )
    if "smithplates.codegen.sql#sqlPrimaryKey" not in title_traits:
        raise ValueError("Smithy projection did not apply sqlPrimaryKey to Item.title")
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(completed.stdout, encoding="utf-8")
    return projected


def run_provider_generation(
    http_package: Path,
    sql_package: Path,
    output: Path,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
    verify_canonical: bool = True,
    cargo_manifest: Path = ROOT / "rust/Cargo.toml",
    projection_path: Path | None = None,
) -> dict:
    models = load_packages(
        http_package,
        sql_package,
        version=version,
        canonical_dir=canonical_dir,
        verify_canonical=verify_canonical,
    )

    def generate(projected: Path) -> dict:
        project_models(
            http_package,
            sql_package,
            projected,
            version=version,
            canonical_dir=canonical_dir,
            verify_canonical=verify_canonical,
        )
        output.mkdir(parents=True, exist_ok=True)
        projected_path = projected.resolve()
        output_path = output.resolve()
        subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--locked",
                "--manifest-path",
                str(cargo_manifest),
                "--example",
                "model_package_provider",
                "--",
                "--model",
                str(projected_path),
                "--output",
                str(output_path),
            ],
            cwd=cargo_manifest.parent,
            check=True,
        )
        files = sorted(
            path.relative_to(output).as_posix()
            for path in output.rglob("*")
            if path.is_file()
        )
        if not files:
            raise ValueError("provider generation produced no files")
        texts = [
            (output / path).read_text(encoding="utf-8", errors="ignore")
            for path in files
            if path.endswith((".py", ".ts", ".rs", ".java"))
        ]
        if not any("class Item" in text for text in texts):
            raise ValueError(
                "generated HTTP/SQL provider output does not contain Item models"
            )
        if not any("title" in text for text in texts):
            raise ValueError(
                "generated provider output does not contain the fixture member"
            )
        return {
            "version": json.loads((http_package / MANIFEST).read_text(encoding="utf-8"))["version"],
            "models": sorted(models),
            "files": files,
        }

    if projection_path is not None:
        return generate(Path(projection_path))
    with tempfile.TemporaryDirectory(prefix="model-package-projection-") as tmp:
        return generate(Path(tmp) / "projected.json")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--http-package", type=Path, required=True)
    parser.add_argument("--sql-package", type=Path, required=True)
    parser.add_argument("--version")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--projection", type=Path)
    parser.add_argument("--canonical-dir", type=Path)
    parser.add_argument("--no-canonical-check", action="store_true")
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args(argv)
    try:
        canonical = args.canonical_dir
        verify_canonical = not args.no_canonical_check
        if args.verify_only:
            models = load_packages(
                args.http_package,
                args.sql_package,
                version=args.version,
                canonical_dir=canonical,
                verify_canonical=verify_canonical,
            )
            print("Verified model packages: " + ", ".join(sorted(models)))
            return 0
        if args.output is not None:
            result = run_provider_generation(
                args.http_package,
                args.sql_package,
                args.output,
                version=args.version,
                canonical_dir=canonical,
                verify_canonical=verify_canonical,
                projection_path=args.projection,
            )
            print(
                f"Verified {args.output}: {len(result['models'])} models, "
                f"{len(result['files'])} generated files"
            )
            return 0
        with tempfile.TemporaryDirectory(prefix="model-package-output-") as tmp:
            result = run_provider_generation(
                args.http_package,
                args.sql_package,
                Path(tmp),
                version=args.version,
                canonical_dir=canonical,
                verify_canonical=verify_canonical,
                projection_path=args.projection,
            )
            print(
                f"Verified {result['version']}: {len(result['models'])} models, "
                f"{len(result['files'])} generated files"
            )
        return 0
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Could not verify model packages: {error}") from error


if __name__ == "__main__":
    sys.exit(main())
