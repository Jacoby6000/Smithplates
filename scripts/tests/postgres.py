"""Exercise disposable PostgreSQL fixtures in concurrent, independent pytest processes."""

import os
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import psycopg
import pytest
from testcontainers.core.labels import LABEL_SESSION_ID, SESSION_ID


def containers(session: str) -> list[str]:
    command = ["docker", "ps", "-aq", "--filter", f"label={LABEL_SESSION_ID}={session}"]
    return subprocess.check_output(command, text=True).splitlines()


@pytest.fixture(scope="module", autouse=True)
def configured_server(request: pytest.FixtureRequest) -> Iterator[None]:
    if not Path("configured").exists():
        yield
        return
    # Supply only the hand-written fixture's disposable server, never the caller's DSN.
    dsn = request.getfixturevalue("postgres_container").get_connection_url()
    os.environ["SMITHPLATES_TEST_POSTGRES_DSN"] = dsn
    with psycopg.connect(dsn, autocommit=True) as admin:
        admin.execute("CREATE TABLE sentinel (id integer)")
        databases = "SELECT datname FROM pg_database ORDER BY datname"
        before = admin.execute(databases).fetchall()
        yield
        assert admin.execute(databases).fetchall() == before
        assert admin.execute("SELECT * FROM sentinel").fetchall() == []
        Path("dropped").touch()


def test_clean_database(postgres_dsn: str) -> None:
    assert len(containers(SESSION_ID)) == 1
    with psycopg.connect(postgres_dsn, autocommit=True) as db:
        assert db.info.dbname.startswith("smithplates_test_")
        db.execute("CREATE TABLE sentinel (id integer)")
        db.execute("INSERT INTO sentinel VALUES (1)")
        Path("result").write_text(f"{SESSION_ID} {db.info.dbname}")
    if Path("fail").exists():
        pytest.fail("intentional teardown probe")


def check_result(result: subprocess.CompletedProcess[str], report: Path, fail: bool) -> None:
    if result.returncode != int(fail) or not report.is_file():
        raise AssertionError(result.stdout)
    # Pytest also exits 1 when the expected test failure is followed by a teardown error.
    suites = ET.parse(report).findall("testsuite")
    counts = {"tests": "1", "failures": str(int(fail)), "errors": "0", "skipped": "0"}
    if len(suites) != 1 or any(suites[0].get(key) != value for key, value in counts.items()):
        raise AssertionError(result.stdout)
    cases = suites[0].findall("testcase")
    if len(cases) != 1 or cases[0].get("name") != "test_clean_database":
        raise AssertionError(result.stdout)
    messages = [node.get("message") for node in cases[0].findall("failure")]
    if messages != (["Failed: intentional teardown probe"] if fail else []):
        raise AssertionError(result.stdout)


def probe(fixture: Path, configured: bool, fail: bool) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "test").mkdir()
        shutil.copyfile("templates/python/tests/conftest.py", work / "conftest.py")
        shutil.copyfile(fixture, work / "test/conftest.py")
        shutil.copyfile(__file__, work / "test/test_probe.py")
        if configured:
            (work / "configured").touch()
        if fail:
            (work / "fail").touch()
        env = os.environ.copy()
        for key in ("SMITHPLATES_TEST_POSTGRES_DSN", "PYTEST_ADDOPTS", "PYTHONPATH"):
            env.pop(key, None)
        args = ["-q", "--color=no", "--basetemp=tmp", "--durations=0", "--junitxml=result.xml"]
        result = subprocess.run(
            [sys.executable, "-m", "pytest", *args, "test"],
            cwd=work,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        check_result(result, work / "result.xml", fail)
        assert not configured or (work / "dropped").exists(), result.stdout
        session, name = (work / "result").read_text().split()
        assert not containers(session), "PostgreSQL container left behind"
        setup = next(line for line in result.stdout.splitlines() if " setup " in line)
        server = "supplied DSN" if configured else "generated container"
        outcome = "injected failure" if fail else "success"
        print(f"PASS {fixture.parent.parent} ({server}, {outcome}): {setup}")
        return name


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: postgres.py REPORT")
    tracked = Path("templates/python/tests/sql-uuid/expected/test/conftest.py")
    fresh = Path(sys.argv[1]) / "python/sql-uuid/output/test/conftest.py"
    if not (Path(sys.argv[1]) / "passed").is_file() or not fresh.is_file():
        sys.exit("Expected a successful comparison including python/sql-uuid")
    with ThreadPoolExecutor(max_workers=2) as pool:
        for configured in (False, True):
            success = pool.submit(probe, tracked, configured, False)
            failure = pool.submit(probe, fresh, configured, True)
            if success.result() == failure.result():
                raise AssertionError("Concurrent probes used the same database name")
