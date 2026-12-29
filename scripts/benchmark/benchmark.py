#!/usr/bin/env python3
"""Compare fresh Java Smithy builds of the pinned Python Petstore example on Linux."""

import argparse
import datetime
import difflib
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import time
import zipfile


ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "rust/target/benchmark"
PIN = "e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1"
SQL = "smithplates.codegen.sql.smithy"
MANUAL_MIGRATION_SHA = "5872592d98f35205b4a1b4a7e59e375600a4fb8165ee1de955f9a14f8bd43544"
PETSTORE_SHA = "9796a77001b27f498cd0b7edfecaf3f1ff88d1783cbb1ff6931fc913a67586f0"
MAVEN_MODELS_SHA = "92a80282d3b9f81aee34c7325ff05ab79c774fc753de204e8a2006be5b3fd2bd"
SMITHY = (ROOT / "scripts/lib/smithy-version").read_text().strip()
MAVEN = {
    "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
    "repositories": [{"url": "https://repo.maven.apache.org/maven2"}],
}
CASES = {"http": {"http": "api"}, "sql": {"sql": "db"}, "combined": {"http": "api", "sql": "db"}}


def command(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True).strip()


def save(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def size(files):
    sizes = [path.stat().st_size for path in files if path.is_file()]
    return {"files": len(sizes), "bytes": sum(sizes)}


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def inputs(run):
    def pinned(name):
        return subprocess.check_output(["git", "show", f"{PIN}:{name}"], cwd=ROOT)

    model = "example/petstore-smithy-spec/petstore"
    for path in command("git", "ls-tree", "-r", "--name-only", PIN, model, "modules").splitlines():
        if not path.endswith(".smithy"):
            continue
        if path.startswith(model + "/"):
            dest = run / Path(path).relative_to(model)
        elif "/src/main/resources/META-INF/smithy/" in path:
            dest = run / "models" / Path(path).name
        else:
            continue
        dest.parent.mkdir(exist_ok=True)
        dest.write_bytes(pinned(path))
    (run / "pyproject.toml").write_bytes(pinned("language-test-harnesses/python/pyproject.toml"))
    template = json.loads(pinned("example/python/smithy-build.json.template"))
    return template["plugins"]["smithplates"]["python"]


def rss(pid):
    """Return current RSS in KiB for a process and its descendants."""
    base = Path("/proc") / str(pid)
    try:
        fields = (base / "status").read_bytes().split(b"VmRSS:", 1)
        if len(fields) != 2:
            return 0, 0
        host = int(fields[1].split(None, 1)[0])
        tasks = os.listdir(base / "task")
    except (FileNotFoundError, ProcessLookupError):
        return 0, 0
    children = set()
    for task in tasks:
        # A JVM worker can own the plugin process.
        try:
            children.update((base / "task" / task / "children").read_text().split())
        except (FileNotFoundError, ProcessLookupError):
            continue
    return host, sum(sum(rss(child)) for child in children)


def measure(args, directory, env):
    peak = host_peak = child_peak = samples = 0
    with (directory / "build.log").open("wb") as log:
        start = time.perf_counter_ns()
        with subprocess.Popen(args, cwd=directory, stdout=log, stderr=log, env=env) as proc:
            while proc.poll() is None:
                host, children = rss(proc.pid)
                host_peak = max(host_peak, host)
                child_peak = max(child_peak, children)
                peak = max(peak, host + children)
                samples += 1
                time.sleep(0.002)
            elapsed = (time.perf_counter_ns() - start) / 1e6
    return {
        "exit": proc.returncode,
        "ms": round(elapsed, 2),
        "tree_kib": peak,
        "host_kib": host_peak,
        "children_kib": child_peak,
        "observations": samples,
    }


def maven_models(jars):
    models = {}
    for path in jars:
        with zipfile.ZipFile(path) as jar:
            index = "META-INF/smithy/manifest"
            if index not in jar.namelist():
                continue
            for name in jar.read(index).decode().splitlines():
                if name in models:
                    raise ValueError(f"Duplicate Smithy import: {name}")
                models[name] = jar.read("META-INF/smithy/" + name)
    return models


def install_scala(run, java, env, host_jars):
    project = run / "scala"
    project.mkdir()
    save(project / "smithy-build.json", {"version": "1.0", "maven": MAVEN})
    install = measure([*java, "lock"], project, env)
    if install["exit"]:
        raise RuntimeError(f"Smithy lock failed: {project}/build.log")
    cache = Path(env["SMITHY_MAVEN_CACHE"])
    jars = sorted(cache.rglob("*.jar"))
    lock = json.loads((project / "smithy-lock.json").read_text())
    overlap = [p for p in jars if p.name in host_jars and sha(p) == host_jars[p.name]]
    locked = {f"{a}-{v}.jar" for _, a, v in (key.split(":") for key in lock["artifacts"])}
    if {p.name for p in jars if p not in overlap} != locked:
        raise ValueError("Resolved plugin JARs differ from smithy-lock.json")
    classes = {}
    for feature in ("sql", "http"):
        name = f"smithplates-{feature}-service-renderer-0.12.1.jar"
        with zipfile.ZipFile(next(p for p in jars if p.name == name)) as jar:
            classes[feature] = sum(
                path.startswith("scalate/precompiled/") and path.endswith(".class") for path in jar.namelist()
            )
        if not classes[feature]:
            raise ValueError(f"No precompiled templates in {name}")
    return {
        "install": install,
        "jars": size(jars),
        "precompiled_classes": classes,
        "host_overlap": size(overlap),
        "plugin_jars": size(p for p in jars if p not in overlap),
        "download": size(p for p in cache.rglob("*") if p.suffix in {".jar", ".pom", ".sha1"}),
        "installed": size(cache.rglob("*")),
        "cache_sha256": digest(manifest(cache)),
        "lock_sha256": sha(project / "smithy-lock.json"),
    }


def install_rust(archive, run, env):
    dest = run / "rust"
    dest.mkdir()
    install = measure(["tar", "-xzf", archive, "--strip-components=1"], dest, env)
    if install["exit"]:
        raise RuntimeError(f"Release install failed: {dest}/build.log")
    binary = dest / "bin/smithplates"
    return {
        "install": install,
        "download": size([archive]),
        "archive_sha256": sha(archive),
        "installed": size(p for p in dest.rglob("*") if p != dest / "build.log"),
        "version": command(binary, "--version"),
        "binary_sha256": sha(binary),
    }


def manifest(root):
    return {str(p.relative_to(root)): sha(p) for p in sorted(root.rglob("*")) if p.is_file()}


def release_policy(run, settings):
    pinned = manifest(run / "models")
    installed = manifest(run / "rust/models")
    fixture = {"sources": {d: manifest(run / d) for d in ("api", "db")}, "python": settings}
    result = {
        "fixture": fixture,
        "fixture_sha256": digest(fixture),
        "pinned": pinned,
        "installed": installed,
        "installed_diff": differences(pinned, installed),
    }
    if result["fixture_sha256"] != PETSTORE_SHA:
        result["error"] = "Petstore sources or settings differ from the reviewed fixture"
    elif installed == pinned:
        result["policy"] = "exact"
    elif installed == {**pinned, SQL: MANUAL_MIGRATION_SHA} and (
        (run / "rust/models" / SQL).read_bytes().startswith((run / "models" / SQL).read_bytes())
    ):
        result["policy"] = "unused sqlManualMigration extension"
    else:
        result["error"] = "Unreviewed release IDL change"
    return result


def matched_inputs(run, settings):
    result = release_policy(run, settings)
    try:
        models = maven_models((run / "maven").rglob("*.jar"))
    except (KeyError, ValueError, zipfile.BadZipFile) as error:
        result["error"] = f"Invalid Maven Smithy imports: {error}"
        return result
    imports = {name: hashlib.sha256(data).hexdigest() for name, data in models.items()}
    result.update(imports=imports, imports_sha256=digest(imports))
    traits = {name: value for name, value in imports.items() if name.startswith("smithplates.")}
    if result["imports_sha256"] != MAVEN_MODELS_SHA or result["pinned"] != traits:
        result["error"] = "Maven or pinned Smithy imports differ from the reference"
    if "error" not in result:
        (run / "imports").mkdir()
        for name, data in models.items():
            (run / "imports" / name).write_bytes(data)
    return result


def sample(run, directory, case, target, settings, java, env, imports):
    directory.mkdir()
    features = CASES[case]
    config = {"version": "1.0", "sources": [str(run / name) for name in features.values()]}
    options = {"python": {name: settings[name] for name in features}}
    if target == "scala":
        config["maven"] = MAVEN
        config["plugins"] = {"smithplates": options}
        shutil.copy(run / "scala/smithy-lock.json", directory)
    else:
        config["imports"] = [str(imports)]
    if target == "rust":
        save(directory / "settings.json", options)
        config["plugins"] = {
            "run::smithplates": {
                "command": [str(run / "rust/bin/smithplates"), "--settings", "settings.json"]
            }
        }
    save(directory / "smithy-build.json", config)
    plugin = "model" if target == "host" else "smithplates"
    result = measure([*java, "build", "--plugin", plugin, "--output", "out"], directory, env)
    result["log_sha256"] = sha(directory / "build.log")
    output = directory / "out/source" / plugin
    files = manifest(output)
    result["output"] = size(output / p for p in files)
    if files:
        save(directory / "manifest.json", files)
        result["output"]["sha256"] = sha(directory / "manifest.json")
    return result


def differences(scala, rust):
    return {
        "missing": sorted(scala.keys() - rust.keys()),
        "extra": sorted(rust.keys() - scala.keys()),
        "changed": sorted(p for p in scala.keys() & rust.keys() if scala[p] != rust[p]),
    }


def normalize(directory):
    output = directory / "normalized"
    shutil.copytree(directory / "out/source/smithplates", output)
    with (directory / "ruff.log").open("wb") as log:
        for args in (["check", "--fix-only"], ["format"]):
            subprocess.run(
                ["ruff", *args, "--no-cache", "--config", directory.parent / "pyproject.toml", output],
                cwd=directory.parent,
                check=True,
                stdout=log,
                stderr=log,
            )
    files = manifest(output)
    save(directory / "normalized.json", files)
    return files


def diagnostics(directory, artifacts):
    # Smithy counts plugin artifacts, but run:: writes directly to disk.
    summary = f"Summary: Smithy built 1 projection(s), 1 plugin(s), and {artifacts} artifacts\n"
    return (directory / "build.log").read_bytes().removesuffix(summary.encode()).splitlines(keepends=True)


def compare(run, case):
    scala, rust = (run / f"{case}-{target}-1" for target in ("scala", "rust"))
    left, right = (manifest(d / "out/source/smithplates") for d in (scala, rust))
    diff = difflib.diff_bytes(difflib.unified_diff, diagnostics(scala, len(left)), diagnostics(rust, 0))
    result = {"raw": differences(left, right), "diagnostics": b"".join(diff).decode(errors="replace")}
    if not left or not right:
        return result
    try:
        result["normalized"] = differences(normalize(scala), normalize(rust))
    except subprocess.CalledProcessError as error:
        result["ruff_error"] = str(error)
        return result
    result["normalized_sha256"] = {
        "scala": sha(scala / "normalized.json"),
        "rust": sha(rust / "normalized.json"),
    }
    return result


def summarize(rows):
    hashes = {row["output"].get("sha256") for row in rows}
    logs = {row["log_sha256"] for row in rows}
    if len(hashes) != 1 or None in hashes or any(row["exit"] for row in rows):
        return None
    if len(logs) != 1 or hashlib.sha256(b"").hexdigest() in logs:
        return None
    return {
        key: {"min": min(data), "median": statistics.median(data), "max": max(data)}
        for key in ("ms", "tree_kib", "host_kib", "children_kib")
        if (data := [row[key] for row in rows])
    }


def evaluate(case, report, comparison):
    reasons = []
    if not report["cache_stable"]:
        reasons.append("Maven cache changed")
    for target in ("host", "scala", "rust"):
        key = f"{case}-{target}"
        if key not in report["summary"] or len(report["samples"][key]) != report["rounds"]:
            reasons.append(f"{target}: incomplete, failed, empty or inconsistent output or log")
    if "normalized" not in comparison or any(comparison["normalized"].values()):
        reasons.append("Normalized outputs unavailable or different")
    if comparison["diagnostics"]:
        reasons.append("Diagnostics differ")
    result = {**comparison, "eligible": not reasons, "reasons": reasons}
    if not reasons:
        scala, rust = (report["summary"][f"{case}-{t}"]["ms"]["median"] for t in ("scala", "rust"))
        result["scala_over_rust"] = scala / rust
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--scala-only", action="store_true")
    mode.add_argument("--archive", type=Path, help="trusted release tar.gz")
    parser.add_argument("--samples", type=int, default=3)
    args = parser.parse_args()
    if args.samples < 2 or platform.system() != "Linux":
        parser.error("requires Linux and at least two samples")
    if args.archive and not args.archive.is_file():
        parser.error("missing release archive")
    if args.archive and (not shutil.which("ruff") or command("ruff", "--version") != "ruff 0.15.16"):
        parser.error("the reference formatter is Ruff 0.15.16")
    TARGET.mkdir(parents=True, exist_ok=True)
    run = Path(tempfile.mkdtemp(dir=TARGET, prefix="run."))
    print(f"Results: {run}", flush=True)
    settings = inputs(run)
    coursier = os.getenv("COURSIER") or shutil.which("cs") or "coursier"
    classpath = command(coursier, "fetch", "--classpath", f"software.amazon.smithy:smithy-cli:{SMITHY}")
    java = ["java", "-cp", classpath, "software.amazon.smithy.cli.SmithyCli"]
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("SMITHY_", "JAVA_TOOL_", "_JAVA_", "JDK_JAVA_"))
    }
    env["SMITHY_MAVEN_CACHE"] = str(run / "maven")
    jars = [Path(p) for p in classpath.split(os.pathsep)]
    report = {
        "started": datetime.datetime.now(datetime.UTC).isoformat(),
        "fixture": PIN,
        "checkout": command("git", "rev-parse", "HEAD"),
        "platform": [platform.system(), platform.release(), platform.machine(), len(os.sched_getaffinity(0))],
        "java": subprocess.check_output(
            ["java", "-version"], stderr=subprocess.STDOUT, text=True, env=env
        ).strip(),
        "smithy": command(*java, "--version"),
        "host_jars": size(jars),
        "python": platform.python_version(),
        "coursier": command(coursier, "version"),
        "scala": install_scala(run, java, env, {p.name: sha(p) for p in jars}),
        "rounds": args.samples,
        "samples": {},
        "summary": {},
        "comparison": {},
    }
    targets = ["host", "scala"]
    imports = run / "models"
    if args.archive:
        report["ruff"] = command("ruff", "--version")
        report["rust"] = install_rust(args.archive.resolve(), run, env)
        report["inputs"] = matched_inputs(run, settings)
        if error := report["inputs"].get("error"):
            report["comparison"] = {case: {"eligible": False, "reasons": [error]} for case in CASES}
            save(run / "results.json", report)
            print(error)
            return 1
        imports = run / "imports"
        targets.append("rust")
    save(run / "results.json", report)
    for n in range(args.samples):
        shift = n % len(targets)
        for case in CASES:
            for target in targets[shift:] + targets[:shift]:
                key = f"{case}-{target}"
                directory = run / f"{key}-{n + 1}"
                result = sample(run, directory, case, target, settings, java, env, imports)
                report["samples"].setdefault(key, []).append(result)
                print(directory.name, result, flush=True)
                save(run / "results.json", report)
    report["cache_after_generation"] = size((run / "maven").rglob("*"))
    report["cache_stable"] = (
        report["cache_after_generation"] == report["scala"]["installed"]
        and digest(manifest(run / "maven")) == report["scala"]["cache_sha256"]
    )
    failed = not report["cache_stable"]
    if failed:
        print("Maven cache changed during generation; inspect downloaded artifacts")
    for key, rows in report["samples"].items():
        summary = summarize(rows)
        if summary is None:
            print(f"{key}: failed, empty or inconsistent output or log; inspect sample logs")
            failed = True
        else:
            report["summary"][key] = summary
    save(run / "results.json", report)
    if args.archive:
        for case in CASES:
            result = evaluate(case, report, compare(run, case))
            report["comparison"][case] = result
            failed |= not result["eligible"]
    save(run / "results.json", report)
    print(json.dumps(report["summary"], indent=2))
    for case, result in report["comparison"].items():
        print(case, result.get("scala_over_rust", result["reasons"]))
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
