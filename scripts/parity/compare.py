"""Compare generated files with tracked goldens or another unformatted tree."""

from __future__ import annotations

from collections import defaultdict
from functools import cache
import hashlib
from itertools import islice
import os
from pathlib import Path
import stat
import subprocess
import sys


COLLISION = "python/http-additional-templates-path-collision"
SQL_UNIONS = {
    "python/sql-derive-select-one-join-json-columns",
    "python/sql-json-model-collections",
    "python/sql-json-nested-structure-closure",
    "python/sql-json-structs-containing-unions",
}


@cache
def tracked() -> dict[Path, set[str]]:
    paths = subprocess.check_output(["git", "ls-files", "-z", ":(glob)templates/*/tests/*/expected/**"])
    files: dict[Path, set[str]] = defaultdict(set)
    for path in os.fsdecode(paths).split("\0")[:-1]:
        *parts, name = path.split("/", 5)
        files[Path(*parts)].add(name)
    return files


def write_paths(inventory: Path, paths: set[str]) -> None:
    inventory.write_bytes(b"".join(path + b"\n" for path in sorted(map(os.fsencode, paths))))


def tree(root: Path, inventory: Path | None = None) -> set[str]:
    if root.is_symlink() or not root.is_dir():
        raise ValueError(f"missing or unsafe output directory: {root}")
    files = set()
    directories = [root]
    invalid = []
    while directories:
        for path in directories.pop().iterdir():
            mode = path.lstat().st_mode
            if stat.S_ISDIR(mode):
                directories.append(path)
            else:
                files.add(str(path.relative_to(root)))
                if not stat.S_ISREG(mode):
                    invalid.append(path)
    if inventory:
        write_paths(inventory, files)
    if invalid:
        raise ValueError(f"unexpected file type: {invalid[0]}")
    return files


class Formatters:
    def __init__(self, **env: str) -> None:
        self.env = dict(os.environ, **env)
        self.ruff: Path | None = None

    def normalize(self, language: str, output: Path, case: Path, *, separate_logs: bool = False) -> None:
        harness = Path("language-test-harnesses") / language

        def run(name: str, *command: str | Path) -> None:
            log = case / (f"{name}.log" if separate_logs else "format.log")
            with log.open("ab") as stream:
                result = subprocess.run(command, cwd=harness, env=self.env, stdout=stream, stderr=subprocess.STDOUT)
            if result.returncode:
                raise ValueError(f"Formatter failed; see {log.name}")

        if language == "rust":
            files = sorted(output.rglob("*.rs"))
            if files:
                run("rustfmt", "rustfmt", "--edition", "2024", *files)
        elif language == "python":
            if self.ruff is None:
                run("ruff-check", "uv", "sync", "--locked")
                executable = "Scripts/ruff.exe" if os.name == "nt" else "bin/ruff"
                self.ruff = Path(self.env.get("UV_PROJECT_ENVIRONMENT", ".venv")) / executable
            run("ruff-check", self.ruff, "check", "--fix", "--config", "pyproject.toml", output)
            run("ruff-format", self.ruff, "format", "--config", "pyproject.toml", output)


def difference(left: Path, right: Path, *options: str) -> bytes:
    result = subprocess.run(["diff", *options, left, right], stdout=subprocess.PIPE)
    if result.returncode != 1 or not result.stdout:
        raise ValueError(f"could not compare {left} with {right}")
    return result.stdout


def compare(expected: Path, actual: Path, log: Path, reviewed: Path | None = None, delta: Path | None = None) -> int:
    """Raw comparisons use the entire reference tree without golden exceptions."""
    if reviewed and (not expected.is_dir() or expected.resolve() != expected.absolute()):
        raise ValueError(f"missing or unsafe reference directory: {expected}")
    wanted = tracked()[expected] if reviewed else tree(expected)
    found = tree(actual)
    if not wanted:
        raise ValueError(f"empty reference tree: {expected}")
    changes = bytearray()
    with log.open("wb") as diff:
        for path in sorted(wanted - found):
            diff.write(os.fsencode(f"Missing: {path}\n"))
        for path in sorted(found - wanted):
            diff.write(os.fsencode(f"Extra: {path}\n"))
        for path in sorted(wanted & found):
            left, right = expected / path, actual / path
            data = right.read_bytes()
            if reviewed:
                digest = reviewed / f"{left}.sha256"
                if digest.is_file():
                    actual_digest = hashlib.sha256(data).hexdigest().encode()
                    if actual_digest == digest.read_bytes().removesuffix(b"\n"):
                        continue
                    diff.write(os.fsencode(f"Changed typed client: {path}\n"))
                elif (reviewed / left).is_file():
                    left = reviewed / left
            if left.read_bytes() == data:
                continue
            if delta:
                # The reviewed SQL patches use GNU diff's zero-context hunk boundaries.
                labels = ["--label", f"scala/{path}", "--label", f"rust/{path}"]
                changes.extend(difference(left, right, "-U0", *labels))
            else:
                diff.write(difference(left, right, "-u"))
        if delta:
            recorded = log.parent / "changes"
            recorded.write_bytes(changes)
            if not delta.stat().st_size:
                raise ValueError(f"empty SQL reference: {delta}")
            if delta.read_bytes() != changes:
                diff.write(difference(delta, recorded, "-u"))
    if log.stat().st_size:
        raise ValueError(f"output mismatch; see {log.name}")
    return len(found)


def check(binary: str, report: Path, key: str, formatters: Formatters) -> None:
    case = report / key
    inputs = Path("rust/target/fixtures") / key
    model, settings = inputs / "model.json", inputs / "settings.json"
    if not all(p.is_file() and p.stat().st_size for p in (model, settings)):
        raise ValueError(f"Missing {inputs} inputs. Run scripts/parity/project.sh first.")
    output = case / "output"
    output.mkdir()
    stderr = case / "stderr"
    with model.open("rb") as source, (case / "stdout").open("wb") as out, stderr.open("wb") as err:
        status = subprocess.run(
            [binary, "--settings", settings, "--output", output], stdin=source, stdout=out, stderr=err
        ).returncode
    if status < 0:
        status = 128 - status  # Bash reports 128 plus the signal number.
    (case / "status").write_text(f"{status}\n")
    if key == COLLISION:
        if not status or b"Duplicate resolved output path" not in stderr.read_bytes() or tree(output):
            raise ValueError(f"Expected 'Duplicate resolved output path' and no files; exit {status}")
        return
    if status:
        raise ValueError(f"Generator exited {status}; see stderr")

    language, name = key.split("/")
    expected = Path("templates") / language / "tests" / name / "expected"
    write_paths(case / "expected.paths", tracked()[expected])
    found = tree(output, case / "actual.paths")
    (case / "format.log").touch()
    formatters.normalize(language, output, case)
    delta = Path("scripts/parity/sql-unions") / f"{name}.diff" if key in SQL_UNIONS else None
    compare(expected, output, case / "diff", report / "reviewed", delta)
    if found != tracked()[expected]:
        raise ValueError("Generated paths differed before formatting; see expected.paths and actual.paths")


def main(binary: str, report: Path, keys: list[str]) -> int:
    failed = 0
    formatters = Formatters()
    for key in keys:
        case = report / key
        case.mkdir(parents=True)
        diff = case / "diff"
        diff.touch()
        try:
            check(binary, report, key, formatters)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            failed += 1
            with diff.open("ab") as log:
                log.write(os.fsencode(f"{error}\n"))
            print(f"FAIL {key} (see {key}/diff)")
            for path, limit in ((diff, 40), (case / "stderr", 12), (case / "format.log", 12)):
                if path.is_file():
                    with path.open(errors="replace") as stream:
                        sys.stdout.writelines(islice(stream, limit))
        else:
            print(f"PASS {key}", flush=True)
    print(f"{failed} failed out of {len(keys)}")
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], Path(sys.argv[2]), sys.argv[3:]))
