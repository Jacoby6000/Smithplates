#!/usr/bin/env python3
"""Load feature-core model packages and run provider generation without the aggregate CLI.

Pass explicit staged package directories from smithplates-http-core and
smithplates-sql-core. The fixture verifies each package's inventory, manifest,
schema and canonical models, then runs standalone provider crates through the
model_package_provider example. No aggregate smithplates executable is built
or executed.
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
INVENTORY = "smithplates-model-assets.json"
MANIFEST = "smithplates-model-manifest.json"
SCHEMA_VERSION = 1
VERSION_PATTERN = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
SHA256_PATTERN = re.compile(r"^[a-f0-9]{64}$")
SAFE_MODEL_PATTERN = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.+-]*\.smithy$")
SHAPE_KEYWORDS = (
    "structure",
    "string",
    "integer",
    "long",
    "float",
    "double",
    "bigInteger",
    "bigDecimal",
    "boolean",
    "blob",
    "timestamp",
    "list",
    "map",
    "set",
    "enum",
    "union",
    "service",
    "resource",
    "operation",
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


def integrity(data: bytes) -> dict:
    return {"sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}


def validate_version(version: object) -> str:
    if not isinstance(version, str) or not VERSION_PATTERN.fullmatch(version):
        raise ValueError(f"invalid release version: {version!r}")
    return version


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
            raise ValueError(f"{name}: model is not UTF-8") from error
        if "\r" in text or "\0" in text:
            raise ValueError(f"{name}: expected LF text without NUL bytes")
        if re.findall(r'(?m)^\$version\s*:\s*"([^"]+)"\s*$', text) != ["2.0"]:
            raise ValueError(f'{name}: expected one Smithy $version: "2.0"')
        if re.findall(r"(?m)^namespace\s+([A-Za-z0-9_.]+)\s*$", text) != [namespace]:
            raise ValueError(f"{name}: expected one namespace {namespace}")
        uses: set[str] = set()
        for used_namespace, shape in re.findall(
            r"(?m)^use\s+([A-Za-z0-9_.]+)#([A-Za-z_][A-Za-z0-9_]*)\s*$", text
        ):
            target = f"{used_namespace}#{shape}"
            if target in uses:
                raise ValueError(f"{name}: duplicate use {target}")
            if used_namespace == "smithy.api" and shape not in PRELUDE_SHAPES:
                raise ValueError(f"{name}: unknown smithy.api import {target}")
            uses.add(target)
        code = clean_source(text)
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
                    raise ValueError(f"{name}: unresolved trait namespace @{trait_namespace}#{trait}")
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


def validate_inventory(document: object, feature: str, version: str | None = None) -> dict:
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
    if version is not None and released != version:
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


def validate_manifest(document: object, feature: str, version: str | None = None) -> dict:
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
    if version is not None and released != version:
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


def verify_package(
    directory: Path,
    feature: str,
    *,
    version: str | None = None,
    canonical_dir: Path | None = None,
) -> dict:
    spec = FEATURES[feature]
    models = spec["models"]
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
    inventory = validate_inventory(read_json(directory / INVENTORY), feature, version)
    manifest = validate_manifest(read_json(directory / MANIFEST), feature, version)
    if inventory["version"] != manifest["version"]:
        raise ValueError(f"{MANIFEST}: version differs from {INVENTORY}")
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
    if canonical_dir is not None:
        if canonical_dir.is_symlink() or not canonical_dir.is_dir():
            raise ValueError(f"missing canonical model directory: {canonical_dir}")
        canonical_names = sorted(path.name for path in canonical_dir.iterdir())
        all_models = sorted(
            name for spec in FEATURES.values() for name in spec["models"]
        )
        if canonical_names != all_models:
            raise ValueError(
                "canonical model directory must contain exactly the five canonical models"
            )
        for name in models:
            canonical = canonical_dir / name
            if canonical.is_symlink() or not canonical.is_file():
                raise ValueError(f"expected a regular canonical model file: {name}")
            if loaded[name] != canonical.read_bytes():
                raise ValueError(f"{name}: asset differs from canonical model bytes")
    return manifest


def default_canonical_dir() -> Path | None:
    directory = ROOT / "rust/traits/models"
    return directory if directory.is_dir() else None


def load_packages(
    http_package: Path,
    sql_package: Path,
    *,
    canonical_dir: Path | None = None,
) -> dict[str, bytes]:
    if canonical_dir is None:
        canonical_dir = default_canonical_dir()
    http = verify_package(http_package, "http", canonical_dir=canonical_dir)
    sql = verify_package(sql_package, "sql", canonical_dir=canonical_dir)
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


def run_provider_generation(
    http_package: Path,
    sql_package: Path,
    output: Path,
    *,
    canonical_dir: Path | None = None,
    cargo_manifest: Path = ROOT / "rust/Cargo.toml",
) -> dict:
    models = load_packages(http_package, sql_package, canonical_dir=canonical_dir)
    output.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--manifest-path",
            str(cargo_manifest),
            "--example",
            "model_package_provider",
            "--",
            "--http-package",
            str(http_package),
            "--sql-package",
            str(sql_package),
            "--output",
            str(output),
        ],
        cwd=cargo_manifest.parent,
        check=True,
    )
    files = sorted(path.relative_to(output).as_posix() for path in output.rglob("*") if path.is_file())
    if not files:
        raise ValueError("provider generation produced no files")
    texts = [
        (output / path).read_text(encoding="utf-8", errors="ignore")
        for path in files
        if path.endswith((".py", ".ts", ".rs", ".java"))
    ]
    if not any("class Item" in text for text in texts):
        raise ValueError("generated HTTP/SQL provider output does not contain Item models")
    if not any("title" in text for text in texts):
        raise ValueError("generated provider output does not contain the fixture member")
    return {
        "version": json.loads((http_package / MANIFEST).read_text(encoding="utf-8"))["version"],
        "models": sorted(models),
        "files": files,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--http-package", type=Path, required=True)
    parser.add_argument("--sql-package", type=Path, required=True)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--canonical-dir", type=Path)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args(argv)
    try:
        canonical = args.canonical_dir
        if canonical is None:
            canonical = default_canonical_dir()
        if args.verify_only:
            models = load_packages(
                args.http_package, args.sql_package, canonical_dir=canonical
            )
            print("Verified model packages: " + ", ".join(sorted(models)))
            return 0
        if args.output is not None:
            result = run_provider_generation(
                args.http_package,
                args.sql_package,
                args.output,
                canonical_dir=canonical,
            )
            print(
                f"Verified {args.output}: {len(result['models'])} models, "
                f"{len(result['files'])} generated files"
            )
            return 0
        with tempfile.TemporaryDirectory() as tmp:
            result = run_provider_generation(
                args.http_package,
                args.sql_package,
                Path(tmp),
                canonical_dir=canonical,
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
