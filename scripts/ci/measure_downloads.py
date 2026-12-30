"""Compare cold and download-only workspace fetches in disposable Cargo homes."""

import hashlib
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile
import time
import tomllib
from zipfile import ZipFile

from cargo_cache import CRATES_IO, ROOT

sys.path.insert(0, str(ROOT / "scripts/distribution"))
import package


def snapshot():
    return package.sources(runpy.run_path(str(package.RUST / "traits/package.py"))["assets"]())


def locked(workspace):
    return {
        f"{p['name']}-{p['version']}.crate": p["checksum"]
        for p in tomllib.loads((workspace / "Cargo.lock").read_text())["package"]
        if p.get("source") == CRATES_IO
    }


def key(workspace):
    digest = hashlib.sha256()
    for tool in ("rustc", "cargo"):
        digest.update(subprocess.check_output([tool, "-vV"], cwd=package.RUST))
    for name in ("Cargo.lock", "Cargo.toml", "generator/Cargo.toml", "traits/Cargo.toml", "rust-toolchain.toml"):
        digest.update(hashlib.sha256((workspace / name).read_bytes()).digest())
    return digest.hexdigest()


def restore(archive, home, checksums):
    count = 0
    with ZipFile(archive) as entries:
        for entry in entries.infolist():
            if not re.fullmatch(r"index\.crates\.io-[0-9a-f]+/[^/]+\.crate", entry.filename):
                raise ValueError(entry.filename)
            data = entries.read(entry)
            path = home / "registry/cache" / entry.filename
            if hashlib.sha256(data).hexdigest() != checksums.get(path.name):
                raise ValueError(f"stale archive: {path.name}")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            count += 1
    return count


def cargo_env(home):
    target = str(home / "target")
    return dict(os.environ, CARGO_HOME=str(home), CARGO_TARGET_DIR=target, CARGO_BUILD_BUILD_DIR=target)


def measure(root):
    files = snapshot()
    workspace = root / "workspace"
    for name, data in files.items():
        path = workspace / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    host = package.rustc("host-tuple")
    command = ["cargo", "fetch", "--locked", "--target", host, "--manifest-path", workspace / "Cargo.toml"]

    def fetch(home):
        subprocess.run(command, cwd=package.RUST, env=cargo_env(home), check=True)

    def cached_fetch(label, *, hit):
        home = root / label
        start = time.monotonic()
        archive = root / key(workspace)
        if archive.exists() != hit:
            raise ValueError(f"unexpected cache state: {label}")
        count = restore(archive, home, locked(workspace)) if hit else 0
        prepared = time.monotonic()
        fetch(home)
        end = time.monotonic()
        operation = "restore" if hit else "lookup"
        print(f"{label}: {count} restored; key + {operation} {prepared-start:.3f}s; "
              f"fetch {end-prepared:.3f}s; total {end-start:.3f}s", flush=True)

    start = time.monotonic()
    fetch(root / "cold")
    print(f"cold: fetch {time.monotonic()-start:.3f}s", flush=True)

    start = time.monotonic()
    archive = root / key(workspace)
    downloads = root / "cold/registry/cache"
    with ZipFile(archive, "x") as entries:
        for path in sorted(downloads.glob("index.crates.io-*/*.crate")):
            entries.write(path, path.relative_to(downloads))
    if not entries.namelist():
        raise ValueError("no crates.io downloads")
    print(f"save: {archive.stat().st_size} bytes; key + pack {time.monotonic()-start:.3f}s", flush=True)
    cached_fetch("warm", hit=True)

    # Change the local package version, keeping external downloads identical.
    version = package.release_version(files)
    for name in ("generator/Cargo.toml", "Cargo.lock"):
        path = workspace / name
        text = path.read_text()
        prefix = 'name = "smithplates"\n' if name == "Cargo.lock" else "\n"
        old = f'{prefix}version = "{version}"'
        new = f'{prefix}version = "{version}-measure"'
        if text.count(old) != 1:
            raise ValueError(f"expected one generator version in {name}")
        path.write_text(text.replace(old, new))
        if name == "generator/Cargo.toml":
            # Even a warm home must reject a manifest that disagrees with the lock.
            result = subprocess.run(
                [*command, "--offline"], cwd=package.RUST, env=cargo_env(root / "warm"),
                stderr=subprocess.PIPE, text=True,
            )
            if not result.returncode or "--locked" not in result.stderr:
                raise ValueError(f"expected a locked resolution error: {result.stderr}")
            print("warm: rejected the mismatched manifest", flush=True)
    cached_fetch("changed-lock", hit=False)
    if snapshot() != files:
        raise ValueError("checkout package inputs changed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        measure(Path(tmp))
