"""Historical inputs and file manifests for compatibility checks."""

import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[2]
PIN = "e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1"
UUID_ADAPTER = "8fe9ea104a312e68d382769d7cb85983da82cd07"
REVIEWED_SQL = "32193fa13d2686b213171f0e252d55a2f0bafea4"
TRAITS = "modules/*/src/main/resources/META-INF/smithy/*.smithy"
MAVEN = {
    "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
    "repositories": [{"url": "https://repo.maven.apache.org/maven2"}],
}


def pinned_zip(*paths: str, tree: str = PIN) -> ZipFile:
    # Keep the pinned LF bytes even in a checkout configured for CRLF.
    cmd = ["git", "-c", "core.autocrlf=false", "archive", "--format=zip", tree, *paths]
    return ZipFile(io.BytesIO(subprocess.check_output(cmd, cwd=ROOT)))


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
