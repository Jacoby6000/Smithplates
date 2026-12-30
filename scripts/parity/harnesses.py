"""Run independent suites against private copies of fresh output."""

import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from collections import deque
from concurrent.futures import Future, ThreadPoolExecutor, as_completed
from contextlib import suppress
from glob import glob
from pathlib import Path

from stage import stage

SuiteResults = list[tuple[str, bool]]
INTERRUPTS = (signal.SIGINT, signal.SIGTERM)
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


class Interruption:
    """Share the first interrupt from the runner or a child across suites."""

    def __init__(self) -> None:
        self.signum = 0

    def is_set(self) -> bool:
        return self.signum != 0

    def request(self, signum: int, _frame: object = None) -> None:
        if not self.signum:
            self.signum = signum

    def observe(self, status: int) -> None:
        for signum in INTERRUPTS:
            # A shell can report 128 + signal when its child was interrupted.
            if status in (-signum, 128 + signum):
                self.request(signum)

    def wait(self, child: subprocess.Popen[bytes]) -> None:
        while not self.signum:
            try:
                status = child.wait(timeout=0.25)
            except subprocess.TimeoutExpired:
                continue
            self.observe(status)
            break
        if not self.signum:
            if child.returncode:
                raise subprocess.CalledProcessError(child.returncode, child.args)
            return

        # The leader can exit before the tools launched by the shell.
        with suppress(ProcessLookupError):
            os.killpg(child.pid, self.signum)
            deadline = time.monotonic() + 2
            while time.monotonic() < deadline:
                child.poll()
                os.killpg(child.pid, 0)
                time.sleep(0.05)
            os.killpg(child.pid, signal.SIGKILL)
        child.wait(timeout=2)
        raise subprocess.CalledProcessError(-self.signum, child.args)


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


def run_suite(report: Path, work: Path, language: str, stop: Interruption) -> SuiteResults:
    if stop.is_set():
        return []
    logs = work / "logs"
    try:
        prepare(report, work, language)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        if isinstance(error, subprocess.CalledProcessError):
            stop.observe(error.returncode)
        (logs / f"{language}-stage.log").write_bytes(os.fsencode(f"{error}\n"))
        return [("stage", False)]

    tasks = ["run-tests"] if language in ("java", "python-otel") else ["run-linters", "run-tests"]
    results = []
    # tsx creates a Unix socket whose path must fit in sockaddr_un.
    with tempfile.TemporaryDirectory(dir=None if language == "typescript" else work) as tmp:
        env = dict(os.environ, TMPDIR=tmp, TMP=tmp, TEMP=tmp)
        for task in tasks:
            if stop.is_set():
                break
            script = work / "language-test-harnesses" / language / f"{task}.sh"
            with (logs / f"{language}-{task}.log").open("wb") as log:
                try:
                    # Popen's context manager waits without a deadline on exit.
                    child = subprocess.Popen(
                        [script], cwd=work, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True
                    )
                    stop.wait(child)
                except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
                    log.write(os.fsencode(f"\n{error}\n"))
                    results.append((task, False))
                else:
                    results.append((task, True))
    return results


def main(report: Path, jobs: int, languages: list[str]) -> int:
    root = Path.cwd() / "rust/target/rust-parity"
    failed = False
    stop = Interruption()
    for signum in INTERRUPTS:
        signal.signal(signum, stop.request)
    pending = deque(languages)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        suites: dict[Future[SuiteResults], tuple[str, Path]] = {}
        while pending or suites:
            if stop.is_set():
                pending.clear()
                for future in list(suites):
                    if future.cancel():
                        del suites[future]
                if not suites:
                    break
            elif pending and len(suites) < jobs:
                language = pending.popleft()
                work = Path(tempfile.mkdtemp(prefix=f"harness.{language}.", dir=root))
                (work / "logs").mkdir()
                print(f"==> {language}\nHarness: {work}", flush=True)
                suites[pool.submit(run_suite, report, work, language, stop)] = language, work
                continue
            future = next(as_completed(suites))
            language, work = suites.pop(future)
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
    if stop.is_set():
        print(f"Harness run interrupted by {signal.Signals(stop.signum).name}", file=sys.stderr)
        return 128 + stop.signum
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]))
