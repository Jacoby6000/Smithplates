#!/usr/bin/env python3
"""Exercise the Java Smithy run plugin against the template fixtures."""

import argparse
import collections
import fnmatch
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import variants

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "parity"))
from compare import COLLISION, Formatters, compare, tree


ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "rust/target/rust-java"


def settings(fixture):
    build = json.loads((fixture / "smithy-build.json").read_bytes())
    if build["sources"] != ["smithy"]:
        raise ValueError("expected one smithy/ fixture source")
    config = build["plugins"]["smithplates"]
    # Use the same consumer deck ports as scripts/parity/project.sh.
    python = config.get("python", {})
    for target in (python.get("sql", {}), python.get("http", {}).get("server", {})):
        if "additionalTemplatesDirectory" in target:
            python["enableExternalTemplates"] = True
            target["additionalTemplatesDirectory"] = (
                f"rust/generator/templates/external/{fixture.name}"
            )
    return config


def run(command, log, *, cwd=ROOT, stdin=None, env=None):
    with log.open("wb") as stream:
        result = subprocess.run(
            command,
            cwd=cwd,
            stdin=stdin,
            stdout=stream,
            stderr=subprocess.STDOUT,
            env=env,
        )
    return result.returncode


def check(key, case, smithy, binary, invalid, reviewed, formatters, *, variant=False):
    language, name = key.split("/")
    fixture = ROOT / "templates" / language / "tests" / name
    inputs = fixture / "smithy"
    traits = ROOT / "rust/traits/models"
    if variant:
        inputs = variants.prepare(name, inputs, case, smithy, traits)
    config = case / "settings.json"
    config.write_text(json.dumps(settings(fixture), indent=2) + "\n")
    build = {
        "version": "1.0",
        "sources": [str(inputs)],
        "imports": [str(traits)],
        "plugins": {
            "model": {},
            "run::generated": {
                "command": [binary, "--settings", str(config.relative_to(ROOT))]
            },
        },
    }
    host_config = case / "smithy-build.json"
    host_config.write_text(json.dumps(build, indent=2) + "\n")
    java_log = case / "smithy.log"
    status = run(
        [
            smithy,
            "build",
            "--no-color",
            "--config",
            host_config,
            "--projection",
            "source",
            "--output",
            (case / "build").relative_to(ROOT),
        ],
        java_log,
    )
    source = case / "build/source"
    generated = source / "generated"
    model = source / "model/model.json"
    if not variant and key in invalid:
        validator = invalid[key]
        errors = re.findall(
            r"^─+ +(?:ERROR|DANGER) +─+ +(\S+)$", java_log.read_text(), re.M
        )
        if (
            not status
            or generated.exists()
            or model.exists()
            or set(errors) != {validator}
        ):
            raise ValueError(
                f"expected Smithy validation failure ({validator}); see smithy.log"
            )
        return "INVALID", validator
    if status and key != COLLISION:
        raise ValueError(f"smithy build exited {status}; see smithy.log")
    if not model.is_file():
        raise ValueError("missing projected model; see smithy.log")
    standalone = case / "standalone"
    standalone.mkdir()
    direct_log = case / "standalone.log"
    with model.open("rb") as stream:
        direct_status = run(
            [binary, "--settings", config, "--output", standalone],
            direct_log,
            stdin=stream,
            env=dict(os.environ, SMITHY_ROOT_DIR=str(ROOT)),
        )
    if key == COLLISION:
        for code, log, output in (
            (status, java_log, generated),
            (direct_status, direct_log, standalone),
        ):
            if (
                not code
                or "Duplicate resolved output path" not in log.read_text()
                or tree(output)
            ):
                raise ValueError(
                    f"expected path collision with no files; see {log.name}"
                )
        return "COLLISION", "both commands rejected duplicate paths"
    if direct_status:
        raise ValueError(f"standalone exited {direct_status}; see standalone.log")
    count = compare(standalone, generated, case / "standalone.diff")
    if variant:
        detail = variants.verify(language, name, model, generated)
        return "PASS", f"{count} files; {detail}"
    formatted = case / "formatted"
    shutil.copytree(generated, formatted)
    formatters.normalize(language, formatted, case, separate_logs=True)
    count = compare(fixture.relative_to(ROOT) / "expected", formatted, case / "golden.diff", reviewed)
    return "PASS", f"{count} files"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--variants",
        action="store_true",
        help="build validated counterparts of the fixtures in invalid.txt",
    )
    parser.add_argument(
        "patterns", nargs="*", default=["*"], help="language/fixture globs"
    )
    args = parser.parse_args()
    os.chdir(ROOT)
    smithy = shutil.which(os.getenv("SMITHY_BIN", "smithy"))
    binary = shutil.which(os.getenv("SMITHPLATES_BIN", "rust/target/debug/smithplates"))
    if not binary or not smithy:
        parser.error("missing executable; check SMITHPLATES_BIN and SMITHY_BIN")
    version = subprocess.check_output([smithy, "--version"], text=True).strip()
    expected = (ROOT / "scripts/lib/smithy-version").read_text().strip()
    if version != expected:
        parser.error(f"expected Smithy {expected}, found {version}")
    invalid = {}
    for line in Path(__file__).with_name("invalid.txt").read_text().splitlines():
        key, validator = line.split()
        invalid[key] = validator
    if args.variants:
        keys = sorted(invalid)
    else:
        keys = sorted(
            f"{p.parents[2].name}/{p.parent.name}"
            for p in (ROOT / "templates").glob("*/tests/*/smithy")
        )
    for pattern in args.patterns:
        if not fnmatch.filter(keys, pattern):
            parser.error(f"no fixtures match {pattern!r}")
    TARGET.mkdir(parents=True, exist_ok=True)
    prefix = "variants." if args.variants else "run."
    report = Path(tempfile.mkdtemp(dir=TARGET, prefix=prefix))
    with tempfile.TemporaryDirectory(dir=report) as tmp:
        formatters = Formatters(UV_PROJECT_ENVIRONMENT=f"{tmp}/venv", RUFF_CACHE_DIR=f"{tmp}/ruff")
        return matrix(args, report, keys, smithy, binary, invalid, formatters)


def matrix(args, report, keys, smithy, binary, invalid, formatters):
    label = "Variants" if args.variants else "Ordinary"
    print(f"Report: {report}", flush=True)
    reviewed = report / "reviewed"
    if not args.variants:
        subprocess.run(
            ["python3", "scripts/parity/strict-httpx.py", reviewed], check=True
        )
    counts = collections.Counter()
    for key in keys:
        if not any(fnmatch.fnmatchcase(key, pattern) for pattern in args.patterns):
            continue
        case = report / key
        case.mkdir(parents=True)
        try:
            status, detail = check(
                key,
                case,
                smithy,
                str(Path(binary).absolute()),
                invalid,
                reviewed,
                formatters,
                variant=args.variants,
            )
        except (
            ValueError,
            OSError,
            subprocess.CalledProcessError,
            KeyError,
            SyntaxError,
        ) as error:
            status, detail = "FAIL", str(error)
        counts[status] += 1
        print(f"{label}: {status} {key}: {detail}", flush=True)
    print(
        f"{label}:",
        ", ".join(f"{counts[s]} {s}" for s in ("PASS", "COLLISION", "INVALID", "FAIL")),
    )
    return int(counts["FAIL"] != 0)


if __name__ == "__main__":
    raise SystemExit(main())
