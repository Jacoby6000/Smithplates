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
GUIDE = Path("docs/usage/getting-started.md")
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


def configure(guide, project, feature, variant, binary):
    (project / "model").mkdir(parents=True)
    settings = snippet(guide, f"Configure {feature} generation", "json")
    config = project / "smithy-build.json"
    if variant == "released":
        host = json.loads(snippet(guide, "1. Use the released plugin", "json"))
        if host["maven"]["dependencies"] != ["com.jacoby6000:smithplates-plugin:0.12.1"]:
            raise ValueError("Expected the published 0.12.1 plugin")
        if host["plugins"]["smithplates"] != {}:
            raise ValueError("Expected an empty plugins.smithplates placeholder")
        host["plugins"]["smithplates"] = json.loads(settings)
        config.write_text(json.dumps(host))
    else:
        (project / "tools").mkdir()
        shutil.copy(binary, project / "tools/smithplates")
        shutil.copytree(ROOT / "rust/traits/models", project / "traits")
        config.write_text(snippet(guide, "1. Connect Java Smithy to the CLI", "json"))
        (project / "settings.json").write_text(settings)


def generate(guide, project, feature, smithy):
    commands = snippet(guide, "Run `smithy build`", "sh").splitlines()
    build, listing = map(shlex.split, commands)
    if build[:2] != ["smithy", "build"]:
        raise ValueError("Expected a smithy build command")
    if listing[:1] != ["find"] or listing[2:] != ["-type", "f"]:
        raise ValueError("Expected find <output> -type f")
    subprocess.run([smithy, *build[1:]], cwd=project, check=True)
    files = subprocess.check_output(listing, cwd=project, text=True).splitlines()
    expected = snippet(guide, f"{feature} output", "text").splitlines()
    for name in expected:
        if name not in files or not (project / name).stat().st_size:
            raise ValueError(f"Missing or empty generated file: {name}")


def check(guide, project, feature, model, variant, smithy, binary):
    configure(guide, project, feature, variant, binary)

    def save(path, heading, language):
        (project / path).write_text(snippet(guide, heading, language))

    model_heading = "Author a SQL model" if feature == "SQL" else "Author an HTTP model"
    save(f"model/{model}.smithy", model_heading, "smithy")
    generate(guide, project, feature, smithy)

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
    print(f"PASS {GUIDE}: {variant} {feature} quickstart", flush=True)


def check_custom(guide, project, smithy, binary):
    source = "docs/usage/custom-templates.md"
    print(f"Checking {source}: append a custom artifact", flush=True)
    custom = (ROOT / source).read_text()
    configure(guide, project, "SQL", "preview", binary)
    (project / "model/db.smithy").write_text(snippet(guide, "Author a SQL model", "smithy"))
    deck = project / "my-templates/sql"
    deck.mkdir(parents=True)
    (deck / "readme.askama").write_text(
        snippet(custom, "1. Create a small template tree", "markdown")
    )
    (deck / "outputs.json").write_text(snippet(custom, "2. Declare the deck", "json"))
    heading = "3. Point the language SQL block at it"
    (project / "settings.json").write_text(snippet(custom, heading, "json"))
    command = shlex.split(snippet(custom, heading, "sh"))
    if command[:2] != ["smithy", "build"]:
        raise ValueError(f"{source}: expected a smithy build command")
    subprocess.run([smithy, *command[1:]], cwd=project, check=True)
    readme, repository = snippet(custom, heading, "text").splitlines()
    for name in (readme, repository):
        path = project / name
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"{source}: missing or empty {name}")
    rendered = (project / readme).read_text()
    for expected in ("example.db#WidgetRepository", "create_widget", "get_widget"):
        if expected not in rendered:
            raise ValueError(f"{source}: {readme} lacks {expected!r}")
    print("PASS custom SQL template and bundled repository", flush=True)


def main():
    smithy = executable("SMITHY_BIN", "smithy")
    binary = executable("SMITHPLATES_BIN", str(TARGET / "debug/smithplates"))
    version = subprocess.check_output([smithy, "--version"], text=True).strip()
    if version != "1.71.0":
        raise SystemExit(f"Expected Smithy 1.71.0, found {version}")
    guide = (ROOT / GUIDE).read_text()
    TARGET.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="tutorials.") as work:
        for variant in ("released", "preview"):
            for feature, model in (("SQL", "db"), ("HTTP", "api")):
                project = Path(work) / variant / model
                try:
                    check(guide, project, feature, model, variant, smithy, binary)
                except (KeyError, OSError, TypeError, ValueError, subprocess.CalledProcessError) as exc:
                    raise SystemExit(f"{GUIDE}: {variant} {feature} quickstart: {exc}") from exc
        check_custom(guide, Path(work) / "custom", smithy, binary)


if __name__ == "__main__":
    main()
