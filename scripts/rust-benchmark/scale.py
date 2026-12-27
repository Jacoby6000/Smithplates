#!/usr/bin/env python3
"""Compare two release CLIs on fresh projections, including publication."""

import argparse
import hashlib
import json
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import time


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
        result = subprocess.run(command, input=model, capture_output=True)
        elapsed = time.perf_counter_ns() - start
        if result.returncode:
            raise RuntimeError(f"{binary}: {result.stderr.decode()}")
        files = {
            p.relative_to(out).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in out.rglob("*")
            if p.is_file()
        }
        if not files:
            raise ValueError(f"{binary} generated no files")
        return elapsed, files, (result.stdout, result.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--operations", type=int, default=300)
    parser.add_argument("--groups", type=int, default=12)
    parser.add_argument("--samples", type=int, default=7)
    parser.add_argument("--model", type=Path)
    parser.add_argument("--settings", type=Path)
    args = parser.parse_args()
    if bool(args.model) != bool(args.settings):
        parser.error("supply both --model and --settings")
    if min(args.operations, args.groups, args.samples) < 1:
        parser.error("counts must be positive")
    if args.model:
        model, settings = args.model.read_bytes(), args.settings.read_bytes()
    else:
        model, settings = http(args.operations, args.groups)
    binaries = {
        "baseline": args.baseline.resolve(),
        "candidate": args.candidate.resolve(),
    }
    samples = {key: [] for key in binaries}
    reference = None
    for i in range(args.samples + 1):
        for key in reversed(binaries) if i % 2 else binaries:
            elapsed, files, diagnostics = run(binaries[key], model, settings)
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
                    json.dumps(reference, sort_keys=True).encode()
                ).hexdigest(),
                "samples_ns": samples,
                "median_ns": medians,
                "speedup": medians["baseline"] / medians["candidate"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
