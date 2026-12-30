import os
import shutil
import subprocess
import sys
from fnmatch import fnmatchcase
from pathlib import Path

from compare import COLLISION, tracked, tree


def regular(path: Path) -> bool:
    return path.is_file() and path.resolve() == path


def stage(report: Path, work: Path, language: str, fixtures: list[str]) -> None:
    if not fixtures:
        raise ValueError(f"No fixtures for {language}")
    rust = language == "rust"
    for fixture in fixtures:
        case = Path(fixture).parent
        key = f"{language}/{case.name}"
        if key == COLLISION:
            continue
        run = report / key
        status, output, diff = run / "status", run / "output", run / "diff"
        if not regular(status) or status.read_bytes().rstrip(b"\n") != b"0" or not output.is_dir():
            raise ValueError(f"Missing or failed generation: {key}")
        expected = case / "expected"
        required = tracked()[expected]
        if rust:
            if not regular(report / "passed") or not regular(diff) or diff.stat().st_size:
                raise ValueError(f"Incomplete or failed comparison: {key}. Rerun ./validate --target rust")
            if not required:
                raise ValueError(f"No tracked Rust files: {expected}")
        else:
            required = {p for p in required if fnmatchcase(p, "test/*/test_*_derived_sql.py")}
        files = tree(output)
        for name in sorted(required):
            if name not in files or (rust and not (output / name).stat().st_size):
                raise ValueError(f"Missing generated file: {expected / name}")
        shutil.copytree(output, work / expected, dirs_exist_ok=True)
        if language == "python":
            for test in (work / case / "fresh").glob("test_*.py"):
                test.rename(work / case / test.name)
    if rust:
        (work / "language-test-harnesses/rust/.staged").touch()
        if os.getenv("SMITHPLATES_CLIENT_CACHE"):
            subprocess.run([sys.executable, "scripts/ci/cargo_cache.py", "stage", work], check=True)


if __name__ == "__main__":
    try:
        stage(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], sys.argv[4:])
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
