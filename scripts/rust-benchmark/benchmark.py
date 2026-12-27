#!/usr/bin/env python3
"""Compare fresh Java Smithy builds of the pinned Python Petstore example on Linux."""

import argparse
import datetime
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
SMITHY = "1.71.0"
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
        "lock_sha256": sha(project / "smithy-lock.json"),
    }


def install_rust(archive, run, env):
    dest = run / "rust"
    dest.mkdir()
    install = measure(["tar", "-xzf", archive, "--strip-components=1"], dest, env)
    if install["exit"]:
        raise RuntimeError(f"Release install failed: {dest}/build.log")
    if manifest(run / "models") != manifest(dest / "models"):
        raise ValueError("Release IDL differs from reference")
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


def sample(run, directory, case, target, settings, java, env):
    directory.mkdir()
    features = CASES[case]
    config = {"version": "1.0", "sources": [str(run / name) for name in features.values()]}
    options = {"python": {name: settings[name] for name in features}}
    if target == "scala":
        config["maven"] = MAVEN
        config["plugins"] = {"smithplates": options}
        shutil.copy(run / "scala/smithy-lock.json", directory)
    elif target == "rust":
        config["imports"] = [str(run / "rust/models")]
        save(directory / "settings.json", options)
        config["plugins"] = {
            "run::smithplates": {
                "command": [str(run / "rust/bin/smithplates"), "--settings", "settings.json"]
            }
        }
    else:
        config["imports"] = [str(run / "models")]
    save(directory / "smithy-build.json", config)
    plugin = "model" if target == "host" else "smithplates"
    result = measure([*java, "build", "--plugin", plugin, "--output", "out"], directory, env)
    output = directory / "out/source" / plugin
    files = manifest(output)
    result["output"] = size(output / p for p in files)
    if files:
        save(directory / "manifest.json", files)
        result["output"]["sha256"] = sha(directory / "manifest.json")
    return result


def compare(run, case):
    trees = {}
    for target in ("scala", "rust"):
        directory = run / f"{case}-{target}-1"
        output = directory / "normalized"
        shutil.copytree(directory / "out/source/smithplates", output)
        with (directory / "ruff.log").open("wb") as log:
            for args in (["check", "--fix-only"], ["format"]):
                subprocess.run(
                    ["ruff", *args, "--no-cache", "--config", run / "pyproject.toml", output],
                    cwd=run,
                    check=True,
                    stdout=log,
                    stderr=log,
                )
        trees[target] = manifest(output)
    scala, rust = trees["scala"], trees["rust"]
    return {
        "missing": sorted(scala.keys() - rust.keys()),
        "extra": sorted(rust.keys() - scala.keys()),
        "changed": sorted(p for p in scala.keys() & rust.keys() if scala[p] != rust[p]),
    }


def summarize(rows):
    hashes = {row["output"].get("sha256") for row in rows}
    if len(hashes) != 1 or None in hashes or any(row["exit"] for row in rows):
        return None
    return {
        key: {"min": min(data), "median": statistics.median(data), "max": max(data)}
        for key in ("ms", "tree_kib", "host_kib", "children_kib")
        if (data := [row[key] for row in rows])
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--scala-only", action="store_true")
    mode.add_argument("--archive", type=Path, help="trusted rust-dist release tar.gz")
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
    coursier = shutil.which("cs") or "coursier"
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
        "samples": {},
        "summary": {},
        "comparison": {},
    }
    targets = ["host", "scala"]
    if args.archive:
        report["ruff"] = command("ruff", "--version")
        report["rust"] = install_rust(args.archive.resolve(), run, env)
        targets.append("rust")
    save(run / "results.json", report)
    for n in range(args.samples):
        shift = n % len(targets)
        for case in CASES:
            for target in targets[shift:] + targets[:shift]:
                key = f"{case}-{target}"
                directory = run / f"{key}-{n + 1}"
                result = sample(run, directory, case, target, settings, java, env)
                report["samples"].setdefault(key, []).append(result)
                print(directory.name, result, flush=True)
                save(run / "results.json", report)
    report["cache_after_generation"] = size((run / "maven").rglob("*"))
    failed = report["cache_after_generation"] != report["scala"]["installed"]
    if failed:
        print("Maven cache size changed during generation; inspect downloaded artifacts")
    for key, rows in report["samples"].items():
        summary = summarize(rows)
        if summary is None:
            print(f"{key}: failed, empty or inconsistent output; inspect sample logs")
            failed = True
        else:
            report["summary"][key] = summary
    save(run / "results.json", report)
    for case in CASES:
        if all(f"{case}-{target}" in report["summary"] for target in ("scala", "rust")):
            diff = compare(run, case)
            report["comparison"][case] = diff
            failed |= any(diff.values())
    save(run / "results.json", report)
    print(json.dumps(report["summary"], indent=2))
    print("Differences:", report["comparison"])
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
