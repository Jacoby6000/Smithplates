"""Compare two release CLIs on fresh projections, including publication."""

import argparse
import hashlib
import json
import subprocess
import tempfile
import time
from pathlib import Path
from secrets import token_hex
from statistics import median


def http(count, groups):
    operations = []
    shapes = {
        "catalog#Catalog": {
            "type": "service",
            "version": "1",
            "traits": {"smithplates.codegen.http#httpService": {}},
            "operations": operations,
        }
    }
    for i in range(count):
        op = f"catalog#Submit{i}"
        request = f"{op}Input"
        response = f"{op}Output"
        operations.append({"target": op})
        shapes[op] = {
            "type": "operation",
            "input": {"target": request},
            "output": {"target": response},
            "traits": {
                "smithy.api#http": {
                    "method": "POST",
                    "uri": f"/items/{i}",
                    "code": 200,
                },
                "smithy.api#tags": [f"group{i % groups}"],
            },
        }
        shapes[request] = {
            "type": "structure",
            "members": {
                "quantity": {"target": "smithy.api#Integer"},
                "label": {
                    "target": "smithy.api#String",
                    "traits": {"smithy.api#length": {"min": 1}},
                },
            },
        }
        shapes[response] = {
            "type": "structure",
            "members": {"id": {"target": "smithy.api#String"}},
        }
    settings = {
        "server": {"webFramework": "fastapi"},
        "client": {"httpLibrary": "httpx"},
        "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}],
    }
    return json.dumps({"smithy": "2.0", "shapes": shapes}).encode(), json.dumps(
        {"python": {"http": settings}}
    ).encode()


def run(binary, model, settings):
    with tempfile.TemporaryDirectory() as tmp:
        config = Path(tmp) / "settings.json"
        config.write_bytes(settings)
        out = Path(tmp) / "output"
        out.mkdir()
        command = [binary, "--settings", config, "--output", out]
        start = time.perf_counter_ns()
        result = subprocess.run(command, input=model, capture_output=True, check=False)
        elapsed = time.perf_counter_ns() - start
        if result.returncode:
            raise RuntimeError(f"{binary}: {result.stderr.decode()}")
        files = {
            p.relative_to(out).as_posix(): p.read_bytes()
            for p in out.rglob("*")
            if p.is_file()
        }
        if not files:
            raise ValueError(f"{binary} generated no files")
        return elapsed, files, (result.stdout, result.stderr)


def template_files(root):
    return {
        path.relative_to(root): path.read_bytes()
        for group in (
            "fastapi",
            "httpx",
            "py_models",
            "py_bindings",
            "sql_models",
            "sql_repo",
            "sql_support",
        )
        for path in (root / group).rglob("*")
        if path.is_file() and path.suffix in (".py", ".askama", ".txt")
    }


def runtime_settings(settings, root):
    config = json.loads(settings)
    python = config["python"]
    if "templateSourcesDirectory" in python:
        raise ValueError("baseline must use bundled templates")
    python.update(enableExternalTemplates=True, templateSourcesDirectory=str(root))
    return json.dumps(config).encode()


def probe_pages(python):
    # Only feature keys are case insensitive. Null HTTP sides are absent.
    features = {key.lower(): value for key, value in python.items()}
    http = features.get("http", {})
    defaults = {"models"} | {
        side for side in ("server", "client") if isinstance(http.get(side), dict)
    }
    targets = {
        target
        for output in http.get("outputs", [])
        for target in output.get("targets", defaults)
    }
    if "server" in targets:
        yield ("fastapi/app_factory.py",)
    if "client" in targets:
        yield ("httpx/client_registry.txt",)
    if targets & {"server", "client"}:
        yield ("py_bindings/operation_bindings.py",)
    if "models" in targets:
        yield ("py_models/structure.py", "py_models/enum.py", "py_models/union.py")
    if "sql" in features:
        yield ("sql_models/protocol.py.askama",)
        dialects = [
            name
            for name in ("sqlite", "postgres")
            if (features["sql"].get(name) or {}).get("enable") is True
        ]
        if dialects:
            yield ("sql_repo/method.py.askama",)
        for dialect in dialects:
            yield (f"sql_support/{dialect}_transaction.py.askama",)


def check_sources(binary, model, settings, sources):
    """Require one marker per selected renderer in a single untimed run."""
    groups = probe_pages(json.loads(settings)["python"])
    markers = {pages: token_hex(16).encode() for pages in groups}
    if not markers:
        raise ValueError("No runtime templates to probe: only static outputs selected")
    edits = {name: marker for pages, marker in markers.items() for name in pages}
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for name, data in sources.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            if marker := edits.get(name.as_posix()):
                data += b"\n# " + marker + b"\n"
            path.write_bytes(data)
        _, files, _ = run(binary, model, runtime_settings(settings, root))
        for pages, marker in markers.items():
            if not any(marker in data for data in files.values()):
                raise ValueError(f"Missing runtime template edit: {' or '.join(pages)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path, nargs="?")
    parser.add_argument(
        "--template-sources",
        type=Path,
        help="Compare one binary with bundled and filesystem Python templates",
    )
    parser.add_argument("--operations", type=int, default=300)
    parser.add_argument("--groups", type=int, default=12)
    parser.add_argument("--samples", type=int, default=7)
    parser.add_argument("--model", type=Path)
    parser.add_argument("--settings", type=Path)
    args = parser.parse_args()
    if bool(args.candidate) == bool(args.template_sources):
        parser.error("supply either a candidate binary or --template-sources")
    if bool(args.model) != bool(args.settings):
        parser.error("supply both --model and --settings")
    if min(args.operations, args.groups, args.samples) < 1:
        parser.error("counts must be positive")
    if args.model:
        model, settings = args.model.read_bytes(), args.settings.read_bytes()
    else:
        model, settings = http(args.operations, args.groups)
    extra = {}
    baseline = args.baseline.resolve(strict=True)
    if args.template_sources:
        root = args.template_sources.resolve(strict=True)
        sources = template_files(root)
        check_sources(baseline, model, settings, sources)
        binaries = {"bundled": baseline, "runtime": baseline}
        configs = {"bundled": settings, "runtime": runtime_settings(settings, root)}
        extra["template_sha256"] = {
            name.as_posix(): hashlib.sha256(data).hexdigest()
            for name, data in sorted(sources.items())
        }
    else:
        binaries = {
            "baseline": baseline,
            "candidate": args.candidate.resolve(strict=True),
        }
        configs = dict.fromkeys(binaries, settings)
    samples = {key: [] for key in binaries}
    reference = None
    for i in range(args.samples + 1):
        for key in reversed(binaries) if i % 2 else binaries:
            elapsed, files, diagnostics = run(binaries[key], model, configs[key])
            if reference is None:
                reference, messages = files, diagnostics
            if files != reference:
                paths = sorted(
                    name
                    for name in files.keys() | reference.keys()
                    if files.get(name) != reference.get(name)
                )
                raise ValueError(f"{key}: output differs: {paths[:10]}")
            if diagnostics != messages:
                raise ValueError(f"{key}: stdout/stderr differs")
            if i:
                samples[key].append(elapsed)
    medians = {key: median(values) for key, values in samples.items()}
    if args.template_sources:
        if sources != template_files(root):
            raise ValueError("Template sources changed during benchmark")
        extra["runtime_over_bundled"] = median(
            r / b for r, b in zip(samples["runtime"], samples["bundled"], strict=True)
        )
    else:
        extra["speedup"] = medians["baseline"] / medians["candidate"]
    manifest = {
        path: hashlib.sha256(content).hexdigest() for path, content in reference.items()
    }
    print(
        json.dumps(
            {
                "binary_sha256": {
                    k: hashlib.sha256(p.read_bytes()).hexdigest()
                    for k, p in binaries.items()
                },
                "model_sha256": hashlib.sha256(model).hexdigest(),
                "settings_sha256": hashlib.sha256(settings).hexdigest(),
                "files": len(reference),
                "manifest_sha256": hashlib.sha256(
                    json.dumps(manifest, sort_keys=True).encode()
                ).hexdigest(),
                "samples_ns": samples,
                "median_ns": medians,
                **extra,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
