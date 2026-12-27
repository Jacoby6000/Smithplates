#!/usr/bin/env python3
"""Build and run the SQL and HTTP quickstarts from docs/usage/getting-started.md."""

import os
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "rust/target"
HARNESS = ROOT / "language-test-harnesses/python"


def snippet(guide, heading, language):
    parts = re.split(rf"^###? {re.escape(heading)}\n", guide, flags=re.M)
    if len(parts) != 2:
        raise ValueError(f"Expected one heading: {heading}")
    section = re.split(r"^###? ", parts[1], maxsplit=1, flags=re.M)[0]
    blocks = re.findall(rf"^```{language}\n(.+?)^```$", section, re.M | re.S)
    if len(blocks) != 1:
        raise ValueError(f"Expected one {language} block under {heading}")
    return blocks[0]


def executable(variable, default):
    path = shutil.which(os.getenv(variable, default))
    if not path:
        raise SystemExit(f"Missing executable; check {variable} (default: {default})")
    return Path(path).absolute()


def check(guide, project, feature, model, smithy, binary):
    (project / "model").mkdir(parents=True)
    (project / "tools").mkdir()
    shutil.copy(binary, project / "tools/smithplates")
    shutil.copytree(ROOT / "rust/traits/models", project / "traits")

    def save(path, heading, language):
        (project / path).write_text(snippet(guide, heading, language))

    save("smithy-build.json", "1. Connect Java Smithy to the CLI", "json")
    save("settings.json", f"Configure {feature} generation", "json")
    model_heading = "Author a SQL model" if feature == "SQL" else "Author an HTTP model"
    save(f"model/{model}.smithy", model_heading, "smithy")
    wiring = f"Minimal {feature} wiring (Python)"
    script = f"check_{feature.lower()}.py"
    save(script, wiring, "python")

    build = shlex.split(snippet(guide, "Run `smithy build`", "sh").splitlines()[0])
    if build[:2] != ["smithy", "build"]:
        raise ValueError("Expected a smithy build command")
    subprocess.run([smithy, *build[1:]], cwd=project, check=True)

    path, *command = shlex.split(snippet(guide, wiring, "sh"))
    if not path.startswith("PYTHONPATH=") or command != ["python", script]:
        raise ValueError(f"Unexpected {feature} quickstart command")
    env = dict(
        os.environ,
        UV_PROJECT_ENVIRONMENT=str(project.parent / "venv"),
        PYTHONPATH=path.removeprefix("PYTHONPATH="),
        PYTHONOPTIMIZE="0",
    )
    subprocess.run(
        ["uv", "run", "--locked", "--project", HARNESS, "--python", ">=3.12", *command],
        cwd=project,
        env=env,
        check=True,
    )
    print(f"PASS {feature} quickstart", flush=True)


def main():
    smithy = executable("SMITHY_BIN", "smithy")
    binary = executable("SMITHPLATES_BIN", str(TARGET / "debug/smithplates"))
    version = subprocess.check_output([smithy, "--version"], text=True).strip()
    if version != "1.71.0":
        raise SystemExit(f"Expected Smithy 1.71.0, found {version}")
    guide = (ROOT / "docs/usage/getting-started.md").read_text()
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="tutorials.") as work:
        for feature, model in (("SQL", "db"), ("HTTP", "api")):
            check(guide, Path(work) / model, feature, model, smithy, binary)


if __name__ == "__main__":
    main()
