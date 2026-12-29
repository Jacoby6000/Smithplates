"""Exercise the unpacked and standalone CLIs on the build host."""

import json
import os
import subprocess
from pathlib import Path

import assets


MODEL = b"""{"smithy":"2.0","shapes":{
  "example#Inventory":{"type":"service","version":"1","operations":[{"target":"example#Read"}],
    "traits":{"smithplates.codegen.http#httpService":{}}},
  "example#Read":{"type":"operation","input":{"target":"smithy.api#Unit"},
    "output":{"target":"example#Item"},"traits":{"smithy.api#readonly":{},
    "smithy.api#tags":["items"],"smithy.api#http":{"method":"GET","uri":"/item","code":200}}},
  "example#Item":{"type":"structure","members":{"title":{"target":"smithy.api#String"}}}
}}"""


def run(stage: Path, install: Path, version: str, host: str) -> None:
    inventory = assets.verify(stage, version, host)
    for name, member in assets.members(host).items():
        if (stage / name).read_bytes() != (install / member).read_bytes():
            raise ValueError(f"{name} differs from archived {member}")

    project = stage / "consumer project"
    custom = project / "custom templates"
    custom.mkdir(parents=True)
    settings = project / "client settings.json"
    settings.write_text(json.dumps({"typescript": {
        "enableExternalTemplates": True,
        "http": {
            "client": {"httpLibrary": "fetch", "additionalTemplatesDirectory": custom.name},
            "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}],
        },
    }}), encoding="utf-8")
    (custom / "outputs.json").write_text(json.dumps({"shared": [{
        "id": "summary", "artifactKind": "src", "template": "summary.txt",
        "binding": {"type": "service"}, "outputPath": "summary.txt",
    }]}), encoding="utf-8")
    (custom / "summary.txt").write_text('{% include "name.txt" %}', encoding="utf-8")

    env = {"PATH": str(project / "absent"), "SMITHY_ROOT_DIR": str(project)}
    if os.name == "nt":
        env["SystemRoot"] = os.environ["SystemRoot"]
    flat = assets.standalone(host)
    for cli in (install / "bin" / assets.executable(host), stage / flat):
        output = project / f"{cli.name} output"
        output.mkdir()
        reported = subprocess.check_output([cli, "--version"], cwd=output, env=env, text=True)
        if reported.strip() != f"smithplates {version}":
            raise ValueError(f"{cli.name}: expected version {version}, got {reported!r}")
        for prefix in ("API", "SDK"):
            (custom / "name.txt").write_text(prefix + " {{ service.id }}", encoding="utf-8")
            subprocess.run(
                [cli, "--settings", settings, "--output", output],
                cwd=output, env=env, input=MODEL, check=True,
            )
            summary = (output / "src/summary.txt").read_text(encoding="utf-8")
            if summary.strip() != f"{prefix} example#Inventory":
                raise ValueError(f"{cli.name}: unexpected template output: {summary!r}")
            if not (output / "src/example/inventory/client/clientRegistry.ts").stat().st_size:
                raise ValueError(f"{cli.name}: empty generated client")
    print(f"Verified {flat} {version}: {inventory['assets'][flat]}", flush=True)
