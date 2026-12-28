"""Check the working tree against the Scala and OpenAPI Generator references."""

import argparse
import hashlib
import io
import os
import subprocess
import sys
from fnmatch import fnmatchcase
from pathlib import Path
from zipfile import ZipFile

PIN = "e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1"
MANIFEST = Path("scripts/rust-parity/v0.12.1.sha256")
SCALA = "scripts/rust-parity/v0.12.1"
FETCH_CLIENTS = {
    f"templates/typescript/tests/{fixture}/expected/src/generated/example/{client}"
    for fixture, client in (
        ("http-fetch-auth-client-api", "authApi/clients/authClient.ts"),
        ("http-fetch-auth-client-api", "queryAuthApi/clients/queryAuthClient.ts"),
        ("http-fetch-combined-api", "warehouseApi/clients/warehouseClient.ts"),
        ("http-fetch-websocket-api", "chatApi/clients/roomsClient.ts"),
    )
}
ROUTING = (
    "templates/python/tests/http-fastapi-routing-api/expected/src/generated/"
    "smithplates/codegen/http/request_validation.py"
)
RESOURCE = "templates/python/src/http/server/request_validation.py"
TRAITS = "modules/*/src/main/resources/META-INF/smithy/*.smithy"
TREES = (
    "rust/traits/models",
    "example/petstore-smithy-spec/petstore",
    "example/openapi-reference-python/openapi",
    "example/openapi-reference-python/src/generated/client",
    "example/tests/cases",
)


def uuid_deltas():
    """Only listed Python outputs may replace a pinned file, with exact bytes."""
    deltas = {}
    manifest = MANIFEST.with_name("python-sql-uuid.sha256")
    for line in manifest.read_text().splitlines():
        original, current, path = line.split("  ")
        if path in deltas or not fnmatchcase(path, "templates/python/tests/sql-*/expected/*.py"):
            sys.exit(f"Unexpected UUID delta: {path}")
        deltas[path] = bytes.fromhex(original), bytes.fromhex(current)
    return deltas


def file_digests(files, deltas=None):
    remaining = dict(deltas or {})
    for path, data in files:
        content = hashlib.sha256(data).digest()
        if path in remaining:
            original, current = remaining.pop(path)
            if content != current:
                sys.exit(f"Changed UUID output: {path}")
            content = original
        yield path, content
    if remaining:
        sys.exit(f"Missing UUID outputs: {sorted(remaining)}")


def group(path):
    if path.startswith(SCALA + "/"):
        return SCALA
    if path.startswith("templates/"):
        parts = path.split("/")
        if len(parts) >= 5 and parts[2] == "tests":
            if parts[4] in ("smithy", "smithy-build.json", "expected"):
                return "/".join(parts[:4])
    return next((tree for tree in TREES if path.startswith(tree + "/")), None)


def pinned_files():
    command = ["git", "archive", "--format=zip", PIN, "templates", "modules", "example"]
    with ZipFile(io.BytesIO(subprocess.check_output(command))) as archive:
        for path in archive.namelist():
            if fnmatchcase(path, TRAITS):
                yield f"rust/traits/models/{Path(path).name}", archive.read(path)
            elif not path.endswith("/") and group(path):
                # The released plugin copied this resource verbatim; its golden was stale.
                yield path, archive.read(RESOURCE if path == ROUTING else path)


def tracked_files(roots):
    for mode in ("--cached", "--others"):
        command = ["git", "ls-files", "-z", mode, "--exclude-standard", "--", *roots]
        for path in os.fsdecode(subprocess.check_output(command)).split("\0"):
            if group(path) not in roots:
                continue
            file = Path(path)
            if mode == "--others" or not file.is_file() or file.is_symlink():
                sys.exit(f"Expected a tracked regular file: {path}")
            data = file.read_bytes()
            if path == "rust/traits/models/smithplates.codegen.sql.smithy":
                # Check the appended migration IDL separately from the exact Scala prefix.
                extension = hashlib.sha256(data[4267:]).hexdigest()
                if extension != "37579d0784274db46bdd2ae04b3a1a6fecfd993b86e1886181f3f9b2f0322073":
                    sys.exit(f"Unexpected migration trait definitions: {path}")
                data = data[:4267]
            yield path, data


def working_files(expected):
    originals = {path.removeprefix(SCALA + "/"): data for path, data in tracked_files([SCALA])}
    if originals.keys() != FETCH_CLIENTS:
        sys.exit(f"Unexpected or missing Scala references: {originals.keys() ^ FETCH_CLIENTS}")

    for path, data in tracked_files(expected):
        if path in FETCH_CLIENTS:
            original = originals[path]
            before = b"    this.fetchFn = fetchFn;\n"
            after = b"    this.fetchFn = fetchFn.bind(globalThis);\n"
            if original.count(before) != 1 or data != original.replace(before, after):
                sys.exit(f"Expected only the fetch receiver correction: {path}")
            data = original
        yield path, data


def hashes(files):
    groups = {}
    for path, content in sorted(files):
        digest = groups.setdefault(group(path), hashlib.sha256())
        digest.update(path.encode() + b"\0" + content)
    return {name: digest.hexdigest() for name, digest in groups.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from-pin", action="store_true", help="print original hashes")
    args = parser.parse_args()
    os.chdir(Path(__file__).resolve().parents[2])
    if args.from_pin:
        for name, digest in hashes(file_digests(pinned_files())).items():
            print(f"{digest}  {name}")
        return

    expected = {}
    for line in MANIFEST.read_text().splitlines():
        digest, name = line.split("  ")
        expected[name] = digest
    if len(expected) != 55 + len(TREES) or not expected.keys() >= set(TREES):
        sys.exit(f"Incomplete v0.12.1 manifest: {MANIFEST}")
    actual = hashes(file_digests(working_files(expected), uuid_deltas()))
    errors = []
    for name, digest in expected.items():
        if actual.get(name) != digest:
            errors.append(f"{'changed' if name in actual else 'missing'}: {name}")
    if errors:
        sys.exit(f"Baseline differs from {PIN}:\n" + "\n".join(errors))
    print("Verified v0.12.1 references and Python SQL UUID deltas")


if __name__ == "__main__":
    main()
