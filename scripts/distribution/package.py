#!/usr/bin/env python3
"""Package the native CLI and its standalone Rust workspace (Python 3.11.4+)."""

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import runpy
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path, PurePosixPath

import assets
import smoke
from plugin_docs import source_files


SCRIPTS = Path(__file__).resolve().parent
RUST = SCRIPTS.parents[1] / "rust"
DIST = RUST / "target/dist"
# Match smithplates-codegen-assets for both resources and editable pages.
ASSET_SUFFIXES = {".json", ".py", ".pyi", ".rs", ".ts", ".askama", ".txt", ".j2"}


def sources(traits: dict[str, bytes]) -> dict[str, bytes]:
    files = {"LICENSE": traits["LICENSE"]}
    for name in (
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "traits/Cargo.toml",
        "generator/Cargo.toml",
        "generator/examples/embed.rs",
    ):
        files[name] = (RUST / name).read_bytes()
    for name, data in traits.items():
        if name.startswith("models/"):
            files[f"traits/{name}"] = data
    for folder in ("traits/src", "generator/src", "generator/templates"):
        for path in (RUST / folder).rglob("*"):
            if path.is_file() and path.suffix in ASSET_SUFFIXES:
                files[path.relative_to(RUST).as_posix()] = path.read_bytes()

    templates = RUST.parent / "templates"
    for language in assets.BUNDLED_LANGUAGES:
        root = templates / language
        resources = [root / "base_config.json"]
        resources.extend(p for p in (root / "src").rglob("*") if p.suffix in ASSET_SUFFIXES)
        for path in resources:
            files[f"generator/resources/{path.relative_to(templates).as_posix()}"] = path.read_bytes()
        check_resources(files, language)
    return files


def check_resources(files: dict[str, bytes], language: str) -> None:
    # A missing helper can otherwise go unnoticed when testing a different target.
    root = PurePosixPath("generator/resources") / language / "src"
    directories = ["db"] if language == "java" else ["http/client", "http/models"]
    if language == "python":
        directories.extend(
            [
                "http/server",
                "http/telemetry",
                "db",
                "db/migrations",
                "db/telemetry",
            ]
        )
    decks = [root / directory / "outputs.json" for directory in directories]
    if language == "rust":
        decks.append(root / "http/client/get.json")
    for path in decks:
        if str(path) not in files:
            raise ValueError(f"missing output deck: {path}")
        deck = json.loads(files[str(path)])
        for group in [deck.get("shared", []), *deck.get("variants", {}).values()]:
            for item in group:
                name = item.get("filePath") or item["template"]
                if name.endswith(".ssp"):
                    continue
                base = path.parent
                if base.name == "models" and name.startswith("models/"):
                    base = base.parent
                if str(base / name) not in files:
                    raise ValueError(f"{path}: missing resource {name}")


def archive(directory: Path, name: str, files: dict[str, bytes]) -> Path:
    """Normalize order, owner, timestamps and permissions, including the gzip header."""
    dest = directory / f"{name}.tar.gz"
    with dest.open("wb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb", mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w") as tar:
            for path, data in sorted(files.items()):
                entry = tarfile.TarInfo(f"{name}/{path}")
                entry.size = len(data)
                entry.mode = 0o755 if path.startswith("bin/") else 0o644
                tar.addfile(entry, io.BytesIO(data))
    return dest


def unpack(artifact: Path, directory: Path, expected: dict[str, bytes]) -> Path:
    root = directory / artifact.name.removesuffix(".tar.gz")
    with tarfile.open(artifact) as tar:
        if tar.getnames() != [f"{root.name}/{path}" for path in sorted(expected)]:
            raise ValueError(f"unexpected or missing files in {artifact.name}")
        if any(not member.isfile() for member in tar):
            raise ValueError(f"expected only regular files in {artifact.name}")
        tar.extractall(directory, filter="data")
    for path, data in expected.items():
        if (root / path).read_bytes() != data:
            raise ValueError(f"{artifact.name}: contents differ for {path}")
    return root


def release_version(files: dict[str, bytes]) -> str:
    generator = tomllib.loads(files["generator/Cargo.toml"].decode())
    traits = tomllib.loads(files["traits/Cargo.toml"].decode())
    version = generator["package"]["version"]
    if traits["package"]["version"] != version:
        raise ValueError("smithplates and smithplates-traits versions must match")
    return version


def rustc(option: str) -> str:
    return subprocess.check_output(["rustc", "--print", option], cwd=RUST, text=True).strip()


def check_target(host: str, smoke_target: str | None, runner_arch: str | None) -> None:
    if host not in assets.NATIVE_TARGETS:
        raise ValueError(f"unsupported native target: {host}")
    if smoke_target is None and host != assets.BASELINE:
        raise ValueError(f"{host} is a dry-run target only; use --smoke {host}")
    if smoke_target is not None and smoke_target != host:
        raise ValueError(f"expected native target {smoke_target}, got {host}")
    arch = "ARM64" if host.startswith("aarch64-") else "X64"
    if runner_arch and runner_arch != arch:
        raise ValueError(f"expected a native {arch} runner, got {runner_arch}")


def dependency_notices(packages: list[dict], workspace: Path) -> dict[str, bytes]:
    # Git workspace members can share the root crate's license. Only inherit
    # from a loaded crate at the same URL and revision, never an arbitrary parent.
    crates = {Path(p["manifest_path"]).parent: p["source"] for p in packages}
    files = {}
    for package in packages:
        source = package["source"]
        root = Path(package["manifest_path"]).parent
        dependency = f"{package['name']}-{package['version']}"
        if source is None:
            if not root.resolve().is_relative_to(workspace.resolve()):
                raise ValueError(f"path dependency outside the source archive: {dependency}")
            continue
        base = root
        if source.startswith("git+"):
            if not re.fullmatch(r"git\+[^?#]+\?rev=([0-9a-f]{40})#\1", source):
                raise ValueError(f"expected a full Git revision for {dependency}")
            for parent in root.parents:
                if crates.get(parent) == source:
                    base = parent

        roots = {base, root}
        scans = [directory.iterdir() for directory in roots]
        src = root / "src"
        if not src.is_symlink():
            scans.append(src.rglob("*"))

        licensed = False
        for paths in scans:
            for path in paths:
                if path.is_dir() and not path.is_symlink():
                    continue
                name = path.name.upper()
                if not name.startswith(("LICENSE", "COPYING", "COPYRIGHT", "NOTICE")):
                    continue
                if path.is_symlink() or not path.is_file():
                    raise ValueError(f"expected a regular notice file: {path}")
                data = path.read_bytes()
                if not data.strip():
                    raise ValueError(f"empty notice file: {path}")
                licensed |= path.parent in roots and name.startswith(("LICENSE", "COPYING"))
                key = f"licenses/{dependency}/{path.relative_to(base).as_posix()}"
                if files.setdefault(key, data) != data:
                    raise ValueError(f"conflicting dependency notices: {key}")
        if not licensed:
            raise ValueError(f"missing license for {dependency}")
    return files


def check_mirrors(packages: list[dict], workspace: Path) -> None:
    """Check both directions so removing a local copy cannot skip validation."""
    roots = {}
    for crate in packages:
        name = crate["name"]
        if name.startswith("smithplates-"):
            if name in roots:
                raise ValueError(f"duplicate provider dependency: {name}")
            roots[name] = Path(crate["manifest_path"]).parent

    def inventory(directory, extensions):
        return {
            path.relative_to(directory).as_posix(): path.read_bytes()
            for path in directory.rglob("*")
            if path.is_file() and path.suffix in extensions
            and path.relative_to(directory).parts[0] != "external"
        }

    def compare(directory, expected, extensions):
        actual = inventory(workspace / directory, extensions)
        for key in sorted(actual.keys() | expected.keys()):
            if expected.get(key) != actual.get(key):
                raise ValueError(f"stale provider mirror: {directory}/{key}")

    core = roots["smithplates-codegen-core"]
    resources = inventory(core / "config", ASSET_SUFFIXES)
    # Language decks, helpers and telemetry belong to their provider crates.
    misplaced = inventory(core / "resources", ASSET_SUFFIXES)
    if misplaced:
        raise ValueError(
            f"provider resource belongs in its language provider: smithplates-codegen-core/resources/{sorted(misplaced)[0]}"
        )
    pages = {}
    for name in ("http-python", "http-rust", "http-typescript", "jpa-java", "sql-python"):
        provider = roots[f"smithplates-{name}"]
        resources.update(inventory(provider / "resources", ASSET_SUFFIXES))
        pages.update(inventory(provider / "templates", ASSET_SUFFIXES))
    ureq = roots["smithplates-http-rust-ureq"] / "src/runtime.rs"
    resources["rust/src/http/client/ureq/runtime.rs"] = ureq.read_bytes()
    compare("generator/resources", resources, ASSET_SUFFIXES)
    compare("generator/templates", pages, ASSET_SUFFIXES)
    models = {}
    for feature in ("http", "sql"):
        models.update(inventory(roots[f"smithplates-{feature}-traits"] / "models", {".smithy"}))
    compare("traits/models", models, {".smithy"})


def build(workspace: Path, host: str, offline: bool) -> dict[str, bytes]:
    # Use a fresh target for each build, even if a shared target is configured.
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    env = dict(
        os.environ,
        CARGO_TARGET_DIR=str(workspace / "target"),
        TMPDIR=str(workspace),
        CARGO_PROFILE_RELEASE_STRIP="symbols",
        CARGO_INCREMENTAL="0",
    )
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        [
            f"--remap-path-prefix={workspace}=/smithplates",
            f"--remap-path-prefix={cargo_home}=/cargo",
        ]
    )
    locked = ["--frozen" if offline else "--locked", "--manifest-path", workspace / "Cargo.toml"]
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", host, *locked],
        cwd=RUST,
        env=env,
    )
    packages = json.loads(metadata)["packages"]
    notices = dependency_notices(packages, workspace)
    check_mirrors(packages, workspace)
    subprocess.run(["cargo", "build", "--release", *locked], cwd=RUST, env=env, check=True)
    if offline:
        outputs = subprocess.check_output(
            ["cargo", "run", "--release", *locked, "-p", "smithplates", "--example", "embed"],
            cwd=RUST,
            env=env,
        )
        if not outputs.strip():
            raise ValueError("the embedding example generated no artifacts")
    cli = workspace / "target/release" / assets.executable(host)
    rust_docs = Path(rustc("sysroot")) / "share/doc/rust"
    return {
        f"bin/{cli.name}": cli.read_bytes(),
        "licenses/rust/COPYRIGHT-library.html": (rust_docs / "COPYRIGHT-library.html").read_bytes(),
        "licenses/rust/MIT.txt": (rust_docs / "licenses/MIT.txt").read_bytes(),
        **notices,
    }


def build_consumer(workspace: Path, version: str) -> Path:
    # A sibling application with its own workspace, dependency resolution and target.
    app = workspace.parent / "consumer"
    (app / "src").mkdir(parents=True)
    shutil.copyfile(SCRIPTS / "consumer.rs", app / "src/main.rs")
    shutil.copyfile(workspace / "Cargo.lock", app / "Cargo.lock")
    manifest = app / "Cargo.toml"
    manifest.write_text(
        f"""[workspace]

[package]
name = "dist-consumer"
version = "{version}"
edition = "2024"

[dependencies]
smithplates = {{ path = "../{workspace.name}/generator", version = "={version}" }}
smithplates-traits = {{ path = "../{workspace.name}/traits", version = "={version}" }}
serde_json = {{ version = "1", features = ["preserve_order", "arbitrary_precision"] }}
""",
        encoding="utf-8",
    )
    # Cargo adds the consumer itself to the copied lockfile without fetching crates.
    subprocess.run(
        [
            "cargo",
            "build",
            "--offline",
            "--manifest-path",
            manifest,
            "--target-dir",
            app / "target",
        ],
        cwd=RUST,
        env=dict(os.environ, TMPDIR=str(app), CARGO_PROFILE_DEV_DEBUG="0"),
        check=True,
    )
    return app / "target/debug/dist-consumer"


def check_assets(stage: Path, check: Path, install: Path, version: str, host: str) -> None:
    assets.verify(check, version, host)
    if (stage / assets.INVENTORY).read_bytes() != (check / assets.INVENTORY).read_bytes():
        raise ValueError("non-reproducible standalone inventory")
    for name, member in assets.members(host).items():
        expected = (install / member).read_bytes()
        if (check / name).read_bytes() != expected:
            raise ValueError(f"{name} differs from archived {member}")

        # Exercise the download verifier with a missing file and a same-size edit.
        path = check / name
        original = path.rename(check / "original")
        for fault in ("missing", "modified"):
            if fault == "modified":
                path.write_bytes(bytes([expected[0] ^ 1]) + expected[1:])
            try:
                assets.verify(check, version, host)
            except ValueError as error:
                if name not in str(error):
                    raise
            else:
                raise ValueError(f"accepted {fault} asset: {name}")
        original.replace(path)
    print("Standalone inventories match. All six files match the archive.", flush=True)
    print("Rejected missing and modified copies of each standalone asset.", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--smoke", metavar="TARGET",
        help="build once on this native target, test the package and discard it",
    )
    mode.add_argument(
        "--verify",
        action="store_true",
        help="rebuild offline, compare archives and assets, and check CLI output against a Rust host",
    )
    parser.add_argument(
        "--manifest", action="store_true",
        help="also stage and exercise the x86-64 Linux executable manifest (requires --verify)",
    )
    parser.add_argument(
        "--docs-dir", metavar="DIR",
        help="declare a repository-relative plugin documentation directory in --manifest",
    )
    args = parser.parse_args()
    if args.manifest and not args.verify:
        parser.error(f"--manifest requires --verify on {assets.BASELINE}")
    if args.docs_dir is not None:
        if not args.manifest:
            parser.error("--docs-dir requires --manifest")
        source_files(RUST.parent, args.docs_dir)
    host = rustc("host-tuple")
    check_target(host, args.smoke, os.environ.get("RUNNER_ARCH"))
    if args.manifest:
        import manifest

    traits = runpy.run_path(str(RUST / "traits/package.py"))["assets"]()
    files = sources(traits)
    version = release_version(files)
    base = f"smithplates-{version}"
    output = RUST / "target" if args.smoke else DIST
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output, prefix="native package ") as tmp:
        stage = Path(tmp)
        source = archive(stage, f"{base}-src", files)
        workspace = unpack(source, stage / "build", files)
        distribution = traits | build(workspace, host, False)
        binary = archive(stage, f"{base}-{host}", distribution)
        assets.stage(stage, version, host, distribution)
        if args.smoke or args.verify:
            install = unpack(binary, stage / "clean install", distribution)
            smoke.run(stage, install, version, host)
            if args.smoke:
                return
        manifest_args = []
        if args.manifest:
            manifest.stage(stage, version, host, docs_dir=args.docs_dir)
            manifest.verify(stage, version, host)
            manifest_args.append(stage / assets.MANIFEST)
        if args.verify:
            check = stage / "check"
            check.mkdir()
            # Rebuild the same snapshot, even if a contributor edits the checkout.
            other = archive(check, f"{base}-src", dict(reversed(files.items())))
            standalone = unpack(other, check, files)
            rebuilt = traits | build(standalone, host, True)
            archive(check, f"{base}-{host}", rebuilt)
            assets.stage(check, version, host, rebuilt)
            for artifact in (source, binary):
                if artifact.read_bytes() != (check / artifact.name).read_bytes():
                    raise ValueError(f"non-reproducible archive: {artifact.name}")
            print("Source and binary archives match across clean builds.", flush=True)
            check_assets(stage, check, install, version, host)
            if args.manifest:
                manifest.stage(check, version, host, docs_dir=args.docs_dir)
                if (stage / assets.MANIFEST).read_bytes() != (check / assets.MANIFEST).read_bytes():
                    raise ValueError("non-reproducible executable manifest")
            consumer = build_consumer(standalone, version)
            subprocess.run(
                [
                    SCRIPTS / "test-offline.sh",
                    install,
                    consumer,
                    version,
                    standalone / "generator/templates",
                    stage / assets.standalone(host),
                    *manifest_args,
                ],
                cwd=stage,
                check=True,
            )

        for artifact in (source, binary):
            digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
            checksum = stage / f"{artifact.name}.sha256"
            checksum.write_text(f"{digest}  {artifact.name}\n", encoding="ascii")
            published = artifact.replace(DIST / artifact.name)
            checksum.replace(DIST / checksum.name)
            print(f"{published.name}: {published.stat().st_size:,} bytes, {digest}")
        assets.publish(stage, DIST, host, include_manifest=args.manifest)
        print(f"Standalone assets: {DIST / assets.INVENTORY}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Could not package Smithplates: {error}") from error
