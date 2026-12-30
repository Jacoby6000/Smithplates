"""Run independent suites against private copies of fresh output."""

import os
import shutil
import subprocess
import sys
import tempfile
from collections import deque
from concurrent.futures import ThreadPoolExecutor, as_completed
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


def run_suite(report: Path, work: Path, language: str) -> list[tuple[str, bool]]:
    logs = work / "logs"
    try:
        prepare(report, work, language)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        (logs / f"{language}-stage.log").write_bytes(os.fsencode(f"{error}\n"))
        return [("stage", False)]

    tasks = ["run-tests"] if language in ("java", "python-otel") else ["run-linters", "run-tests"]
    results = []
    # tsx creates a Unix socket whose path must fit in sockaddr_un.
    with tempfile.TemporaryDirectory(dir=None if language == "typescript" else work) as tmp:
        env = dict(os.environ, TMPDIR=tmp, TMP=tmp, TEMP=tmp)
        for task in tasks:
            script = work / "language-test-harnesses" / language / f"{task}.sh"
            with (logs / f"{language}-{task}.log").open("wb") as log:
                try:
                    subprocess.run([script], cwd=work, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
                except (OSError, subprocess.CalledProcessError) as error:
                    log.write(os.fsencode(f"\n{error}\n"))
                    results.append((task, False))
                else:
                    results.append((task, True))
    return results


def main(report: Path, jobs: int, languages: list[str]) -> int:
    root = Path.cwd() / "rust/target/rust-parity"
    failed = False
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        suites = {}
        for language in languages:
            work = Path(tempfile.mkdtemp(prefix=f"harness.{language}.", dir=root))
            (work / "logs").mkdir()
            print(f"==> {language}\nHarness: {work}", flush=True)
            suites[pool.submit(run_suite, report, work, language)] = language, work
        for future in as_completed(suites):
            language, work = suites[future]
            try:
                results = future.result()
            except OSError as error:
                print(f"FAIL {language}: {error}", file=sys.stderr)
                failed = True
                continue
            for task, passed in results:
                if passed:
                    print(f"PASS {language} {task}", flush=True)
                else:
                    log = work / "logs" / f"{language}-{task}.log"
                    print(f"FAIL {language} {task}: {log}", file=sys.stderr)
                    with log.open(errors="replace") as stream:
                        sys.stderr.writelines(deque(stream, maxlen=15))
                    failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]))
