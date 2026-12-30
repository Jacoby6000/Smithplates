"""Check the probe's verdict with real pytest reports, without Docker."""

import subprocess
import sys
from pathlib import Path

import pytest
from postgres import check_result

INJECTED = 'pytest.fail("intentional teardown probe")'


@pytest.mark.parametrize(
    ("body", "teardown", "valid"),
    [
        ("pass", "pass", True),
        (INJECTED, "pass", True),
        (INJECTED, 'pytest.fail("cleanup failed")', False),
        (INJECTED + "\ntest_extra = test_clean_database", "pass", False),
        ('pytest.fail("other failure")', "pass", False),
    ],
)
def test_probe_report(tmp_path: Path, body: str, teardown: str, valid: bool) -> None:
    (tmp_path / "test_probe.py").write_text(
        "import pytest\n"
        "@pytest.fixture(autouse=True)\n"
        "def fixture():\n"
        "    yield\n"
        f"    {teardown}\n"
        "def test_clean_database():\n"
        f"    {body}\n"
    )
    result = subprocess.run(
        [sys.executable, "-m", "pytest", "-q", "--junitxml=result.xml", "test_probe.py"],
        cwd=tmp_path,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    fail = body != "pass"
    assert result.returncode == int(fail), result.stdout
    report = tmp_path / "result.xml"
    if valid:
        check_result(result, report, fail)
    else:
        with pytest.raises(AssertionError):
            check_result(result, report, fail)
