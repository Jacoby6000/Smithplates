#!/usr/bin/env python3
"""Run the SQL and HTTP quickstarts against the published plugin and Rust preview."""

import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SETUP = Path("docs/usage/getting-started.md")
SCALA = Path("docs/tutorials/scala.md")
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
    blocks = re.findall(rf"^```{language}\n(.+?)^```$", section, re.M | re.S)
    if len(blocks) != 1:
        raise ValueError(f"{source}: expected one {language} block under {heading}")
    return blocks[0]


def executable(variable, default):
    path = shutil.which(os.getenv(variable, default))
    if not path:
        raise SystemExit(f"Missing executable; check {variable} (default: {default})")
    return Path(path).absolute()


def configure(guide, project, feature, variant, binary):
    (project / "model").mkdir(parents=True)
    settings = snippet(guide, f"Configure {feature} generation", "json")
    config = project / "smithy-build.json"
    if variant == "released":
        host = json.loads(snippet(SCALA, "1. Use the released plugin", "json"))
        if host["maven"]["dependencies"] != ["com.jacoby6000:smithplates-plugin:0.12.1"]:
            raise ValueError(f"{SCALA}: expected the published 0.12.1 plugin")
        if host["plugins"]["smithplates"] != {}:
            raise ValueError(f"{SCALA}: expected an empty plugins.smithplates placeholder")
        host["plugins"]["smithplates"] = json.loads(settings)
        config.write_text(json.dumps(host))
    else:
        (project / "tools").mkdir()
        shutil.copy(binary, project / "tools/smithplates")
        shutil.copytree(ROOT / "rust/traits/models", project / "traits")
        config.write_text(snippet(SETUP, "Connect Java Smithy to the CLI", "json"))
        (project / "settings.json").write_text(settings)


def generate(guide, project, smithy):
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


def check(guide, project, feature, model, variant, smithy, binary):
    configure(guide, project, feature, variant, binary)

    def save(path, heading, language):
        (project / path).write_text(snippet(guide, heading, language))

    model_heading = "Author a SQL model" if feature == "SQL" else "Author an HTTP model"
    save(f"model/{model}.smithy", model_heading, "smithy")
    generate(guide, project, smithy)

    wiring = f"Minimal {feature} wiring (Python)"
    script = f"check_{feature.lower()}.py"
    save(script, wiring, "python")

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
    print(f"PASS {guide}: {variant} {feature} quickstart", flush=True)


def check_custom(project, smithy, binary):
    print(f"Checking {CUSTOM}: append a custom artifact", flush=True)
    configure(SQLITE, project, "SQL", "preview", binary)
    (project / "model/db.smithy").write_text(snippet(SQLITE, "Author a SQL model", "smithy"))
    deck = project / "my-templates/sql"
    deck.mkdir(parents=True)
    (deck / "readme.askama").write_text(
        snippet(CUSTOM, "1. Create a small template tree", "markdown")
    )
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


def main():
    smithy = executable("SMITHY_BIN", "smithy")
    binary = executable("SMITHPLATES_BIN", str(TARGET / "debug/smithplates"))
    version = subprocess.check_output([smithy, "--version"], text=True).strip()
    expected = (ROOT / "scripts/lib/smithy-version").read_text().strip()
    if version != expected:
        raise SystemExit(f"Expected Smithy {expected}, found {version}")
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="tutorials.") as work:
        try:
            for variant in ("released", "preview"):
                for guide, feature, model in ((SQLITE, "SQL", "db"), (HTTP, "HTTP", "api")):
                    context = f"{guide}: {variant} {feature} quickstart"
                    project = Path(work) / variant / model
                    check(guide, project, feature, model, variant, smithy, binary)
            context = f"{CUSTOM}: custom SQL template"
            check_custom(Path(work) / "custom", smithy, binary)
        except (KeyError, OSError, TypeError, ValueError, subprocess.CalledProcessError) as exc:
            raise SystemExit(f"{context}: {exc}") from exc


if __name__ == "__main__":
    main()
