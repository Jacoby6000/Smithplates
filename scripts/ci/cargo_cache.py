"""Stage only Cargo 1.101's per-package build directories for the Rust client."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import tomllib


ROOT = Path(__file__).resolve().parents[2]
CLIENT = Path("language-test-harnesses/rust")
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
INPUTS = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "run-linters.sh", "run-tests.sh")


def config_hashes(crate):
    home = os.getenv("CARGO_HOME")
    cargo_home = crate / home if home else Path.home() / ".cargo"
    # Lookup runs before the client is copied below rust/target/rust-parity.
    staging = ROOT / "rust/target/rust-parity"
    parents = (*reversed(staging.parents), staging, *reversed(crate.parents), crate)
    for directory in dict.fromkeys([cargo_home, *(parent / ".cargo" for parent in parents)]):
        for name in ("config", "config.toml"):  # Cargo prefers the extensionless file.
            path = directory / name
            try:
                data = path.read_bytes()
            except FileNotFoundError:
                continue
            if "include" in tomllib.loads(data.decode()):
                raise ValueError("Cargo configuration includes require a cold build")
            # Cargo resolves relative paths from the config location.
            if path.is_relative_to(ROOT):
                location = ("checkout", path.relative_to(ROOT).as_posix())
            else:
                location = ("external", hashlib.sha256(os.fsencode(path)).hexdigest())
            yield location, hashlib.sha256(data).hexdigest()
            break


def key(crate):
    # The harness owns its output paths. Ignore shared directories from the caller.
    env = os.environ.copy()
    for name in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
        env.pop(name, None)

    def version(*args):
        return subprocess.check_output(args, cwd=crate, env=env, text=True)

    flags = {
        k: v for k, v in env.items()
        if k.startswith(("CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_", "RUSTC_", "CFLAGS_", "CC_"))
        or k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_INCREMENTAL", "RUSTC", "CC",
                 "CFLAGS", "CXX", "CXXFLAGS", "LDFLAGS", "RUNNER_OS", "RUNNER_ARCH",
                 "ImageOS", "ImageVersion", "GITHUB_REPOSITORY_ID")
    }
    identity = [
        version("rustc", "-vV"), version("cargo", "-vV"), version("cc", "--version"), flags,
        *(hashlib.sha256((crate / path).read_bytes()).hexdigest() for path in INPUTS),
        *config_hashes(crate),
        hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
    ]
    return "smithplates-main-client-" + hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()


def dependencies(crate):
    lock = tomllib.loads((crate / "Cargo.lock").read_text())
    other = {p["name"] for p in lock["package"] if p.get("source") != CRATES_IO}
    return {
        p["name"] for p in lock["package"]
        if p.get("source") == CRATES_IO and p.get("checksum")
    } - other


def inventory(build, allowed):
    """Reject partial, changed or unexpected entries before installing any of them."""
    digest = hashlib.sha256()
    size = 0
    if build.is_symlink():
        raise ValueError("linked build directory")
    for package in sorted(build.iterdir()):
        if package.name not in allowed or package.is_symlink() or not package.is_dir():
            raise ValueError(f"unexpected package: {package.name}")
        for path in sorted(package.rglob("*")):
            info = path.lstat()
            if path.name == "incremental":
                raise ValueError("incremental build")
            if stat.S_ISDIR(info.st_mode):
                continue
            if not stat.S_ISREG(info.st_mode):
                raise ValueError("expected a regular file")
            size += info.st_size
            digest.update(os.fsencode(path.relative_to(build)) + b"\0")
            digest.update(bytes([info.st_mode & 0o111]))
            digest.update(hashlib.sha256(path.read_bytes()).digest())
    if not size:
        raise ValueError("empty build")
    return f"{digest.hexdigest()} {size}"


def restore(payload, work, target, current):
    build = payload / "build"
    if payload.is_symlink() or (payload / "manifest").is_symlink():
        raise ValueError("linked cache")
    signature = inventory(build, dependencies(work / CLIENT))
    if (payload / "manifest").read_text() != f"{current} {signature}":
        raise ValueError("cache manifest mismatch")
    # Consume the job's disposable copy. Only expose a complete target to Cargo.
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        (Path(tmp) / "debug").mkdir()
        shutil.move(build, Path(tmp) / "debug/build")
        target.parent.mkdir(parents=True, exist_ok=True)
        Path(tmp).rename(target)
    print(f"Rust client: restored dependencies {signature}")


def stage(cache, work, matched):
    crate = work / CLIENT
    if not (crate / ".staged").is_file():
        raise ValueError("client must be staged first")
    target = work / "target" / CLIENT
    if target.exists() or target.is_symlink() or target.resolve() != target.absolute():
        raise ValueError("expected a fresh client target")
    try:
        cache.mkdir(parents=True, exist_ok=True)
        current = key(crate)
        if matched == current:
            restore(cache / "deps", work, target, current)
        else:
            print("Rust client: cold build")
            with (cache / "work").open("x") as marker:
                json.dump([current, str(work)], marker)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Rust client cache unavailable: {error}; building cold")


def save(cache, expected):
    current, path = json.loads((cache / "work").read_text())
    work = Path(path)
    crate = work / CLIENT
    if current != expected or key(crate) != expected or not (crate / ".staged").is_file():
        raise ValueError("client inputs changed")
    allowed = dependencies(crate)
    source = work / "target" / CLIENT / "debug/build"
    if source.resolve() != source.absolute():
        raise ValueError("linked build directory")
    payload = cache / "deps"
    build = payload / "build"
    payload.mkdir()
    build.mkdir()
    for package in source.iterdir():
        if package.name in allowed and package.is_dir() and not package.is_symlink():
            shutil.copytree(package, build / package.name, symlinks=True)
    signature = inventory(build, allowed)
    (payload / "manifest").write_text(f"{expected} {signature}")
    print(f"Rust client: saved dependencies {signature}")


if __name__ == "__main__":
    start = time.monotonic()
    match sys.argv[1:]:
        case ["key"]:
            try:
                print(f"key={key(ROOT / CLIENT)}")
            except (OSError, ValueError, subprocess.CalledProcessError) as error:
                sys.exit(f"Rust client cache unavailable: {error}")
        case ["stage", work]:
            stage(Path(os.environ["SMITHPLATES_CLIENT_CACHE"]), Path(work),
                  os.getenv("SMITHPLATES_CLIENT_MATCH"))
            print(f"Rust client cache staging: {time.monotonic() - start:.2f}s")
        case ["save", cache, expected]:
            save(Path(cache), expected)
            print(f"Rust client cache preparation: {time.monotonic() - start:.2f}s")
        case _:
            sys.exit("Usage: cargo_cache.py key | stage WORK | save CACHE KEY")
