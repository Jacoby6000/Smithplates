"""Historical inputs and file manifests for compatibility checks."""

from fnmatch import fnmatchcase
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
PIN = "e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1"
UUID_ADAPTER = "8fe9ea104a312e68d382769d7cb85983da82cd07"
REVIEWED_SQL = "32193fa13d2686b213171f0e252d55a2f0bafea4"
TRAITS = "modules/*/src/main/resources/META-INF/smithy/*.smithy"
MAVEN = {
    "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
    "repositories": [{"url": "https://repo.maven.apache.org/maven2"}],
}


def pinned(*paths: str, tree: str = PIN) -> dict[str, bytes]:
    # Git archive applies local EOL and export attributes. Read the original blobs.
    listing = subprocess.check_output(["git", "ls-tree", "-rz", tree, "--", *paths], cwd=ROOT)
    blobs = {}
    for row in listing.split(b"\0")[:-1]:
        info, path = row.split(b"\t", 1)
        name = path.decode()
        if not name.startswith("modules/") or fnmatchcase(name, TRAITS):
            blobs[name] = info.split()[2]
    ids = b"".join(oid + b"\n" for oid in blobs.values())
    data = io.BytesIO(subprocess.check_output(["git", "cat-file", "--batch"], input=ids, cwd=ROOT))
    files = {}
    for name, oid in blobs.items():
        actual, kind, size = data.readline().split()
        files[name] = data.read(int(size))
        if actual != oid or kind != b"blob" or data.read(1) != b"\n":
            raise ValueError(f"Invalid Git blob: {name}")
    return files


def save(path: Path, data: object) -> None:
    path.write_text(json.dumps(data, indent=2) + "\n")


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest(root: Path) -> dict[str, str]:
    return {str(p.relative_to(root)): sha(p) for p in sorted(root.rglob("*")) if p.is_file()}


def differences(expected: dict[str, str], actual: dict[str, str]) -> dict[str, list[str]]:
    return {
        "missing": sorted(expected.keys() - actual.keys()),
        "extra": sorted(actual.keys() - expected.keys()),
        "changed": sorted(p for p in expected.keys() & actual.keys() if expected[p] != actual[p]),
    }


if __name__ == "__main__":
    if sys.argv[1:] != ["--fetch"]:
        sys.exit("Usage: python3 scripts/lib/reference.py --fetch")
    # Fetching an existing commit with --depth=1 truncates its visible history.
    missing = [
        rev
        for rev in (PIN, UUID_ADAPTER, REVIEWED_SQL)
        if subprocess.run(["git", "cat-file", "-e", rev], cwd=ROOT).returncode
    ]
    if missing:
        subprocess.run(["git", "fetch", "--no-tags", "--depth=1", "origin", *missing], cwd=ROOT, check=True)
