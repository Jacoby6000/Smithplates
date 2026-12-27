#!/usr/bin/env python3
"""Build, migrate and roll back the Python Petstore with Java Smithy."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
from zipfile import ZipFile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TARGET = ROOT / "rust/target/upgrade"
PIN = "e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1"
LOCK_SHA256 = "30a7e83b21164e0a0b3df67c21a6c2b2db3d950433ba466dc6c211cb71f859d9"
OVERRIDE = "src/generated/petstore/api/petstore/apis/__init__.py"


def save(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def stage(run):
    # Only application-owned files. Each build must supply even the root SQL fixture.
    archive = subprocess.check_output(
        [
            "git",
            "archive",
            f"{PIN}:example",
            "petstore-smithy-spec/petstore",
            "python/smithy-build.json.template",
            "python/pyproject.toml",
            "python/uv.lock",
            "python/src/server",
            "python/tests/test_api.py",
            "python/tests/test_websocket.py",
        ],
        cwd=ROOT,
    )
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        tar.extractall(run, filter="data")
    project = run / "python"
    config = json.loads((project / "smithy-build.json.template").read_text())
    config["maven"] = {
        "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
        "repositories": [{"url": "https://repo.maven.apache.org/maven2"}],
    }
    save(project / "smithy-build.json", config)
    return project


def migrate(project, binary):
    config = json.loads((project / "smithy-build.json").read_text())
    del config["maven"]
    settings = config.pop("plugins")["smithplates"]
    settings["python"]["enableExternalTemplates"] = True
    settings["python"]["http"]["server"]["additionalTemplatesDirectory"] = "custom"
    shutil.copytree(HERE / "custom", project / "custom")
    save(project / "settings.json", settings)

    # Consume the same packaged IDLs as a CLI installation, without source symlinks.
    bundle = subprocess.check_output(
        [sys.executable, ROOT / "rust/traits/package.py", "--output", project], text=True
    ).strip()
    with ZipFile(bundle) as archive:
        archive.extractall(project / "tools")
    config["imports"] = [f"tools/{Path(bundle).stem}/models"]
    installed = project / "tools/smithplates"
    shutil.copy(binary, installed)
    print(f"CLI: {binary} (SHA-256 {hashlib.sha256(installed.read_bytes()).hexdigest()})", flush=True)
    config["plugins"] = {"run::smithplates": {"command": [str(installed), "--settings", "settings.json"]}}
    save(project / "smithy-build-rust.json", config)


def build(project, java, env, name):
    rust = name in {"candidate", "invalid"}
    config = "smithy-build-rust.json" if rust else "smithy-build.json"
    dest = project / "build" / name
    dest.mkdir(parents=True)
    output = dest / "source/smithplates"
    print(f"{name}: {config} -> {output}", flush=True)
    log = dest / "build.log"
    with log.open("wb") as stream:
        result = subprocess.run(
            [*java, "build", "-c", config, "--plugin", "smithplates", "--output", f"build/{name}"],
            cwd=project,
            env=env,
            stdout=stream,
            stderr=stream,
            timeout=180,
        )
    if name == "invalid":
        if result.returncode and "missing_field" in log.read_text() and not manifest(output):
            print("Invalid template rejected without publishing files.", flush=True)
            return
    elif result.returncode == 0 and (output / OVERRIDE).is_file():
        return output
    raise RuntimeError(f"Unexpected Smithy result: {log}\n{log.read_text()[-3000:]}")


def manifest(root):
    return {
        str(path.relative_to(root)): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in sorted(root.rglob("*"))
        if path.is_file()
    }


def compare(reference, actual, expected_changes):
    changed = {p for p in reference.keys() | actual.keys() if reference.get(p) != actual.get(p)}
    if changed != expected_changes:
        raise ValueError(f"Expected differences {sorted(expected_changes)}, found {sorted(changed)}")


def exercise(project, output, env):
    name = output.parents[1].name
    tools = project / ".venv/bin"
    for args in (["check", "--fix-only"], ["format"]):
        subprocess.run(
            [tools / "ruff", *args, "--no-cache", "--config", project / "pyproject.toml", "."],
            cwd=output,
            env=env,
            check=True,
        )
    files = manifest(output)
    save(output.parents[1] / "manifest.json", files)
    for path in (
        "tests/conftest.py",
        "db/migrations/sqlite/v1_initial_schema.sql",
        "db/migrations/postgres/v1_initial_schema.sql",
    ):
        if not (output / path).read_bytes():
            raise ValueError(f"Empty {name} artifact: {path}")
    shutil.copytree(project / "src/server", output / "src/server")
    shutil.copy(project / "pyproject.toml", output)
    for test in (project / "tests").glob("test_*.py"):
        shutil.copy(test, output / "tests")
    shutil.copy(HERE / "check_app.py", output / "tests/test_upgrade.py")
    # Fail before the WebSocket fixture waits for a server whose startup failed.
    subprocess.run(
        [
            tools / "python",
            "-I",
            "-B",
            "-m",
            "pytest",
            "-x",
            "-q",
            "--disable-warnings",
            "-p",
            "no:cacheprovider",
            "tests/test_upgrade.py",
            "tests/test_api.py",
            "tests/test_websocket.py",
            "tests/petstore/db/sqlite",
        ],
        cwd=output,
        env=dict(env, PETSTORE_GENERATOR=name),
        check=True,
        timeout=120,
    )
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scala-only", action="store_true", help="test just the published reference")
    args = parser.parse_args()
    binary = Path(os.environ.get("SMITHPLATES_BIN", ROOT / "rust/target/debug/smithplates")).resolve()
    if not args.scala_only and not (binary.is_file() and os.access(binary, os.X_OK)):
        parser.error(f"Missing executable: {binary}; set SMITHPLATES_BIN or use --scala-only")
    TARGET.mkdir(parents=True, exist_ok=True)
    run = Path(tempfile.mkdtemp(prefix="run.", dir=TARGET))
    print(f"Petstore {PIN}: {run}", flush=True)
    project = stage(run)
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(
            ("SMITHY_", "JAVA_TOOL_", "_JAVA_", "JDK_JAVA_", "PYTEST_", "UV_PROJECT_ENVIRONMENT")
        )
    }
    env.update(SMITHY_MAVEN_CACHE=str(run / "maven"), TMPDIR=str(run))
    cp = subprocess.check_output(
        [
            shutil.which("cs") or "coursier",
            "fetch",
            "--classpath",
            "software.amazon.smithy:smithy-cli:1.71.0",
        ],
        cwd=project,
        env=env,
        text=True,
    ).strip()
    java = ["java", "-cp", cp, "software.amazon.smithy.cli.SmithyCli"]
    subprocess.run([*java, "lock"], cwd=project, env=env, check=True, timeout=180)
    lock = project / "smithy-lock.json"
    if hashlib.sha256(lock.read_bytes()).hexdigest() != LOCK_SHA256:
        raise ValueError(f"{lock} differs from the v0.12.1 benchmark")
    subprocess.run(
        ["uv", "sync", "--quiet", "--locked", "--python", "3.12", "--no-install-project"],
        cwd=project,
        env=env,
        check=True,
    )
    reference = build(project, java, env, "reference")
    raw = manifest(reference)
    original = exercise(project, reference, env)
    if args.scala_only:
        print(f"Published reference passed ({len(raw)} files).")
        return

    migrate(project, binary)
    try:
        template = project / "custom/routes.askama"
        with template.open("a") as stream:
            stream.write("{% if false %}{{ service.missing_field }}{% endif %}\n")
        try:
            build(project, java, env, "invalid")
        finally:
            shutil.copy(HERE / "custom/routes.askama", template)
        candidate = build(project, java, env, "candidate")
        files = exercise(project, candidate, env)
        compare(original, files, {OVERRIDE})
    finally:
        rollback = build(project, java, env, "rollback")
        compare(raw, manifest(rollback), set())
        exercise(project, rollback, env)
        print(f"Rollback restored all {len(raw)} files byte-for-byte.", flush=True)
    print(f"Migration passed: only {OVERRIDE} changed.")


if __name__ == "__main__":
    main()
