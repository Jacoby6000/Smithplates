"""Build and inspect the versioned IDL distribution. Requires Python 3.11+."""

import argparse
import tomllib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

CRATE = Path(__file__).resolve().parent
ROOT = CRATE.parents[1]


def assets() -> dict[str, bytes]:
    files = {"LICENSE": (ROOT / "LICENSE").read_bytes()}
    for model in sorted((CRATE / "models").iterdir()):
        if model.is_symlink() or not model.is_file() or model.suffix != ".smithy":
            raise ValueError(f"Expected a regular Smithy IDL file: {model}")
        files[f"models/{model.name}"] = model.read_bytes()
    if len(files) == 1:
        raise ValueError("Missing Smithplates trait definitions")
    return files


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "target")
    output = parser.parse_args().output
    package = tomllib.loads((CRATE / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    base = f"{package['name']}-{package['version']}"
    files = assets()
    output.mkdir(parents=True, exist_ok=True)
    archive = output / f"{base}.zip"
    with ZipFile(archive, "w") as bundle:
        for name, data in sorted(files.items()):
            bundle.writestr(ZipInfo(f"{base}/{name}"), data, compress_type=ZIP_DEFLATED)

    with ZipFile(archive) as bundle:
        if bundle.namelist() != [f"{base}/{name}" for name in sorted(files)]:
            raise ValueError(f"{archive}: unexpected archive contents")
        for name, data in files.items():
            if bundle.read(f"{base}/{name}") != data:
                raise ValueError(f"{archive}: content mismatch for {name}")
    print(archive)


if __name__ == "__main__":
    main()
