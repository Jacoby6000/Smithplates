"""Prepare a private harness tree from tracked inputs and fresh output."""

import os
import shutil
import subprocess
import sys
from glob import glob
from pathlib import Path

from stage import stage

INPUTS = {
    "python": (
        "templates/python/tests/conftest.py",
        "templates/python/tests/*/mypy-files.txt",
        "templates/python/tests/*/test_*.py",
        "templates/python/tests/*/stubs/*",
        "templates/python/tests/*/fresh/test_*.py",
    ),
    # Telemetry's client typing tests also run the Python project's locked mypy.
    "python-otel": ("language-test-harnesses/python/pyproject.toml", "language-test-harnesses/python/uv.lock"),
    "typescript": (
        "example/typescript/package.json",
        "scripts/lib/typescript.sh",
        "templates/typescript/tests/*/tsconfig.json",
        "templates/typescript/tests/*/*.test.ts",
    ),
}


def prepare(report: Path, work: Path, language: str) -> None:
    # Rust and TypeScript locate their fixtures via git rev-parse.
    subprocess.run(["git", "init", "-q", work], check=True)
    paths = [f"language-test-harnesses/{language}", *INPUTS.get(language, ()), ":!templates/*/tests/*/expected/**"]
    files = subprocess.check_output(["git", "ls-files", "-z", "--", *paths])
    for name in os.fsdecode(files).split("\0")[:-1]:
        target = work / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(name, target, follow_symlinks=False)
    if language == "python-otel":
        (work / "scripts").mkdir()
        shutil.copy2("scripts/parity/build-telemetry.sh", work / "scripts/build-python-otel.sh")
    else:
        stage(report, work, language, sorted(glob(f"templates/{language}/tests/*/smithy")))


if __name__ == "__main__":
    try:
        prepare(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
    except subprocess.CalledProcessError as error:
        print(error, file=sys.stderr)
        # Pass shell-style signal statuses back to the scheduler.
        sys.exit(error.returncode if error.returncode > 0 else 128 - error.returncode)
    except (OSError, ValueError) as error:
        sys.exit(str(error))
