#!/usr/bin/env python3
"""Compile the staged run command and compare its output with the JVM."""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path
from zipfile import ZipFile

STAGE = Path(__file__).resolve().parents[1] / "target" / "smithplates-run"
MAIN = "com.jacoby6000.smithplates.plugin.SmithplatesRun"


def include_templates(metadata: Path, jars: list[Path]) -> None:
    # A single projection only loads a subset of the bundled Scalate classes.
    path = metadata / "reachability-metadata.json"
    data = json.loads(path.read_text())
    for language in ("python", "typescript", "rust"):
        data["resources"].append({"glob": f"{language}/**"})
    for jar in jars:
        with ZipFile(jar) as archive:
            for name in archive.namelist():
                if not name.startswith("scalate/precompiled/"):
                    continue
                binary = name.removesuffix(".class").replace("/", ".")
                if name.endswith("_ssp.class"):
                    data["reflection"].append(
                        {
                            "type": binary,
                            "methods": [{"name": "<init>", "parameterTypes": []}],
                        }
                    )
                elif name.endswith("_ssp$FrameworkNames$1.class"):
                    data["reflection"].append(
                        {"type": binary, "allDeclaredFields": True}
                    )
    path.write_text(json.dumps(data))


def generate(
    command: list[str], model: Path, settings: Path, output: Path
) -> dict[Path, bytes]:
    output.mkdir()
    with model.open("rb") as stdin:
        subprocess.run([*command, str(settings)], cwd=output, stdin=stdin, check=True)
    return {
        p.relative_to(output): p.read_bytes() for p in output.rglob("*") if p.is_file()
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graal-home", required=True, type=Path)
    parser.add_argument("model", type=Path, help="Projected Smithy JSON AST")
    parser.add_argument("settings", type=Path, help="Smithplates settings object")
    args = parser.parse_args()
    tools = args.graal_home.resolve(strict=True) / "bin"
    model = args.model.resolve(strict=True)
    settings = args.settings.resolve(strict=True)
    jars = sorted((STAGE / "lib").glob("*.jar"))
    if not jars:
        parser.error("Run sbtn smithplatesPlugin/stageSmithplatesRun first")
    classpath = os.pathsep.join(map(str, jars))
    target = STAGE / "smithplates-run-native"
    with tempfile.TemporaryDirectory(dir=STAGE) as tmp:
        work = Path(tmp)
        metadata = work / "metadata"
        metadata.mkdir()
        agent = f"-agentlib:native-image-agent=config-output-dir={metadata}"
        reference = generate(
            [str(tools / "java"), agent, "-cp", classpath, MAIN],
            model,
            settings,
            work / "jvm",
        )
        include_templates(metadata, jars)
        image = work / target.name
        subprocess.run(
            [
                tools / "native-image",
                "-march=compatibility",
                "-O2",
                "-H:+UnlockExperimentalVMOptions",
                f"-H:ConfigurationFileDirectories={metadata}",
                "-H:-UnlockExperimentalVMOptions",
                "-cp",
                classpath,
                "-o",
                image,
                MAIN,
            ],
            cwd=work,
            check=True,
        )
        if generate([str(image)], model, settings, work / "native") != reference:
            raise SystemExit("Native output differs from JVM output")
        image.replace(target)
    print(f"Verified {len(reference)} files. Built {target}")


if __name__ == "__main__":
    main()
