#!/usr/bin/env python3
"""Run the HTTP, SQLite and custom template tutorials with the preview CLI."""

import os
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SETUP = Path("docs/usage/getting-started.md")
HTTP = Path("docs/tutorials/http.md")
SQLITE = Path("docs/tutorials/sqlite.md")
CUSTOM = Path("docs/usage/custom-templates.md")
TARGET = ROOT / "rust/target"
HARNESS = ROOT / "language-test-harnesses/python"


def snippet(source: Path, heading: str, language: str) -> str:
    guide = (ROOT / source).read_text()
    parts = re.split(rf"^###? {re.escape(heading)}\n", guide, flags=re.M)
    if len(parts) != 2:
        raise ValueError(f"{source}: expected one heading: {heading}")
    section = re.split(r"^###? ", parts[1], maxsplit=1, flags=re.M)[0]
    blocks: list[str] = re.findall(rf"^```{language}\n(.+?)^```$", section, re.M | re.S)
    if len(blocks) != 1:
        raise ValueError(f"{source}: expected one {language} block under {heading}")
    return blocks[0]


def executable(variable: str, default: str) -> Path:
    path = shutil.which(os.getenv(variable, default))
    if not path:
        raise SystemExit(f"Missing executable; check {variable} (default: {default})")
    return Path(path).absolute()


def configure(project: Path, binary: Path) -> None:
    (project / "model").mkdir(parents=True)
    (project / "tools").mkdir()
    shutil.copy(binary, project / "tools/smithplates")
    shutil.copytree(ROOT / "rust/traits/models", project / "traits")
    (project / "smithy-build.json").write_text(snippet(SETUP, "Connect Java Smithy to the CLI", "json"))


def generate(guide: Path, project: Path, smithy: Path) -> None:
    heading = "Run `smithy build`"
    commands = snippet(guide, heading, "sh").splitlines()
    if len(commands) != 2:
        raise ValueError(f"Expected a build and a file listing under {heading}")
    build, listing = map(shlex.split, commands)
    if build[:2] != ["smithy", "build"]:
        raise ValueError("Expected a smithy build command")
    if listing != ["find", "build/smithy/source/smithplates", "-type", "f"]:
        raise ValueError("Expected find build/smithy/source/smithplates -type f")
    subprocess.run([smithy, *build[1:]], cwd=project, check=True)
    files = subprocess.check_output(listing, cwd=project, text=True).splitlines()
    expected = snippet(guide, heading, "text").splitlines()
    for name in expected:
        if name not in files or not (project / name).stat().st_size:
            raise ValueError(f"Missing or empty generated file: {name}")


def check(guide: Path, project: Path, smithy: Path, binary: Path) -> None:
    configure(project, binary)
    if guide == HTTP:
        feature, model, model_heading = "HTTP", "api", "Author an HTTP model"
        wiring = "Check the route and client"
    else:
        feature, model, model_heading = "SQL", "db", "Author a SQL model"
        wiring = "Check the repository"
    (project / "settings.json").write_text(snippet(guide, f"Configure {feature} generation", "json"))
    (project / f"model/{model}.smithy").write_text(snippet(guide, model_heading, "smithy"))
    generate(guide, project, smithy)

    script = f"check_{feature.lower()}.py"
    (project / script).write_text(snippet(guide, wiring, "python"))

    path, *command = shlex.split(snippet(guide, wiring, "sh"))
    if not path.startswith("PYTHONPATH=") or command != ["python", script]:
        raise ValueError(f"Unexpected {feature} quickstart command")
    env = dict(
        os.environ,
        UV_PROJECT_ENVIRONMENT=str(project / ".venv"),
        PYTHONPATH=path.removeprefix("PYTHONPATH="),
        PYTHONOPTIMIZE="0",
    )
    output = subprocess.check_output(
        ["uv", "run", "--locked", "--project", HARNESS, "--python", ">=3.12", *command],
        cwd=project,
        env=env,
        text=True,
    ).strip()
    expected = snippet(guide, wiring, "text").strip()
    if output != expected:
        raise ValueError(f"Expected {expected!r}, got {output!r}")
    print(f"PASS {guide}: {output}", flush=True)


def check_custom(project: Path, smithy: Path, binary: Path) -> None:
    print(f"Checking {CUSTOM}: append a custom artifact", flush=True)
    configure(project, binary)
    (project / "model/db.smithy").write_text(snippet(SQLITE, "Author a SQL model", "smithy"))
    deck = project / "my-templates/sql"
    deck.mkdir(parents=True)
    (deck / "readme.askama").write_text(snippet(CUSTOM, "1. Create a small template tree", "markdown"))
    (deck / "outputs.json").write_text(snippet(CUSTOM, "2. Declare the deck", "json"))
    heading = "3. Point the language SQL block at it"
    (project / "settings.json").write_text(snippet(CUSTOM, heading, "json"))
    command = shlex.split(snippet(CUSTOM, heading, "sh"))
    if command[:2] != ["smithy", "build"]:
        raise ValueError("Expected a smithy build command")
    subprocess.run([smithy, *command[1:]], cwd=project, check=True)
    readme, repository = snippet(CUSTOM, heading, "text").splitlines()
    for name in (readme, repository):
        path = project / name
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Missing or empty {name}")
    rendered = (project / readme).read_text()
    for expected in ("example.db#WidgetRepository", "create_widget", "get_widget"):
        if expected not in rendered:
            raise ValueError(f"{readme} lacks {expected!r}")
    print("PASS custom SQL template and bundled repository", flush=True)


def main() -> None:
    smithy = executable("SMITHY_BIN", "smithy")
    binary = executable("SMITHPLATES_BIN", str(TARGET / "debug/smithplates"))
    version = subprocess.check_output([smithy, "--version"], text=True).strip()
    expected = (ROOT / "scripts/lib/smithy-version").read_text().strip()
    if version != expected:
        raise SystemExit(f"Expected Smithy {expected}, found {version}")
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="tutorials.") as work:
        try:
            for guide in (HTTP, SQLITE):
                context = str(guide)
                check(guide, Path(work) / guide.stem, smithy, binary)
            context = f"{CUSTOM}: custom SQL template"
            check_custom(Path(work) / "custom", smithy, binary)
        except (KeyError, OSError, TypeError, ValueError, subprocess.CalledProcessError) as exc:
            raise SystemExit(f"{context}: {exc}") from exc


if __name__ == "__main__":
    main()
