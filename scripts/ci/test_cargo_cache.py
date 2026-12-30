"""Exercise cache misses and hits without requiring a client build."""

from contextlib import redirect_stdout
import hashlib
from io import StringIO
import os
from pathlib import Path
import shutil
from subprocess import CompletedProcess
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import cargo_cache as cache
import measure_downloads


def write(path, data=b"dependency"):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


class WorkspaceDownloads(unittest.TestCase):
    def test_charge_key_generation_to_save_hit_and_miss_only(self):
        version = b'name = "smithplates"\nversion = "1.0.0"\n'
        manifest = b"[package]\n" + version
        files = {
            "generator/Cargo.toml": manifest,
            "traits/Cargo.toml": manifest,
            "Cargo.lock": b"[[package]]\n" + version,
        }
        # Simulate one second per key, two per restore and four per fetch.
        elapsed = 0

        def key(workspace):
            nonlocal elapsed
            elapsed += 1
            return hashlib.sha256((workspace / "Cargo.lock").read_bytes()).hexdigest()

        def restore(*args):
            nonlocal elapsed
            elapsed += 2
            return 1

        def cargo(command, *, env, **kwargs):
            nonlocal elapsed
            home = Path(env["CARGO_HOME"])
            self.assertEqual(env["CARGO_BUILD_BUILD_DIR"], str(home / "target"))
            self.assertEqual(env["CARGO_TARGET_DIR"], str(home / "target"))
            if "--offline" in command:
                return CompletedProcess(command, 1, stderr="--locked")
            if home.name == "cold":
                write(home / "registry/cache/index.crates.io-abc/dep-1.0.crate")
            elapsed += 4

        self.enterContext(patch("measure_downloads.time.monotonic", lambda: elapsed))
        self.enterContext(patch("measure_downloads.snapshot", return_value=files))
        self.enterContext(patch("measure_downloads.package.rustc", return_value="host"))
        self.enterContext(patch("measure_downloads.key", key))
        self.enterContext(patch("measure_downloads.restore", restore))
        self.enterContext(patch("measure_downloads.subprocess.run", cargo))
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(StringIO()) as output:
            measure_downloads.measure(Path(tmp))
        log = output.getvalue()
        self.assertIn("cold: fetch 4.000s", log)
        self.assertIn("key + pack 1.000s", log)
        self.assertRegex(log, r"warm: 1 restored; .*total 7\.000s")
        self.assertRegex(log, r"changed-lock: 0 restored; .*total 5\.000s")
        self.assertEqual(elapsed, 4 + 1 + 7 + 5)

    def test_stale_and_unlocked_downloads_never_reach_cargo(self):
        checksums = {"dep-1.0.crate": hashlib.sha256(b"correct").hexdigest()}
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "cache"
            home = Path(tmp) / "home"
            entry = "index.crates.io-abc/dep-1.0.crate"
            for name in (entry, "index.crates.io-abc/unknown.crate", "../config.toml"):
                with ZipFile(archive, "w") as z:
                    z.writestr(name, b"changed")
                with self.assertRaises(ValueError):
                    measure_downloads.restore(archive, home, checksums)
                self.assertFalse(home.exists())
            with ZipFile(archive, "w") as z:
                z.writestr(entry, b"correct")
            self.assertEqual(measure_downloads.restore(archive, home, checksums), 1)
            self.assertEqual((home / "registry/cache" / entry).read_bytes(), b"correct")


class ClientCache(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.payload = self.root / "cache"
        self.build = Path("target") / cache.CLIENT / "debug/build"
        self.dep = Path("serde/1234/out/libserde.rlib")
        self.enterContext(patch.dict(os.environ, HOME=str(self.root / "user"), CARGO_HOME=str(self.root / "cargo")))
        self.enterContext(patch.object(cache, "ROOT", self.harness("checkout")))
        self.compiler = self.enterContext(patch("cargo_cache.subprocess.check_output", return_value="pinned"))
        self.key = cache.key(cache.ROOT / cache.CLIENT)

    def harness(self, name):
        work = self.root / name
        crate = work / cache.CLIENT
        crate.mkdir(parents=True)
        for filename in cache.INPUTS:
            shutil.copyfile(cache.ROOT / cache.CLIENT / filename, crate / filename)
        (crate / ".staged").touch()
        return work

    def populate(self):
        cold = self.harness("cold")
        cache.stage(self.payload, cold, "")
        self.assertFalse((cold / "target").exists())
        build = cold / self.build
        write(build / self.dep)
        write(build / "smithplates-rust-client-tests/1234/out/client-1234")
        write(build / "unexpected/out/lib.rlib")
        write(build.parent / "incremental/old")
        write(build.parents[1] / "release/smithplates")
        cache.save(self.payload, self.key)
        (self.payload / "work").unlink()  # Only deps/ travels between jobs.

    def test_only_registry_dependencies_reach_the_fresh_target(self):
        self.populate()
        work = self.harness("new")
        source = work / cache.CLIENT / "src/lib.rs"
        write(source, b"broken client")
        cache.stage(self.payload, work, self.key)
        self.assertEqual(source.read_bytes(), b"broken client")
        files = [p.relative_to(work) for p in (work / "target").rglob("*") if p.is_file()]
        self.assertEqual(files, [self.build / self.dep])
        with self.assertRaisesRegex(ValueError, "fresh"):
            cache.stage(self.payload, work, self.key)

    def test_staging_and_exact_match_required(self):
        self.populate()
        work = self.harness("new")
        marker = work / cache.CLIENT / ".staged"
        marker.unlink()
        with self.assertRaisesRegex(ValueError, "staged"):
            cache.stage(self.payload, work, self.key)
        marker.touch()
        cache.stage(self.payload, work, self.key + "-other")
        self.assertFalse((work / "target").exists())

    def test_damaged_entries_build_cold(self):
        self.populate()
        work = self.harness("new")
        path = self.payload / "deps/build" / self.dep
        path.write_bytes(b"wrong byte")
        cache.stage(self.payload, work, self.key)
        self.assertFalse((work / "target").exists())
        path.unlink()
        path.symlink_to(work / cache.CLIENT / "Cargo.toml")
        cache.stage(self.payload, work, self.key)
        self.assertFalse((work / "target").exists())

    def test_cargo_home_flags_invalidate_restore_and_save(self):
        self.populate()
        work = self.harness("new")
        config = Path(os.environ["CARGO_HOME"]) / "config.toml"
        write(config, b'[build]\nrustflags = ["--cfg", "first"]\n')
        first = cache.key(cache.ROOT / cache.CLIENT)
        self.assertNotEqual(first, self.key)
        self.assertEqual(cache.key(work / cache.CLIENT), first)
        cache.stage(self.payload, work, self.key)
        self.assertFalse((work / "target").exists())

        write(config, b'[build]\nrustflags = ["--cfg", "second"]\n')
        self.assertNotEqual(cache.key(work / cache.CLIENT), first)
        with self.assertRaisesRegex(ValueError, "changed"):
            cache.save(self.payload, first)

    def test_default_cargo_home_and_legacy_config_precedence(self):
        del os.environ["CARGO_HOME"]
        crate = cache.ROOT / cache.CLIENT
        home = Path.home() / ".cargo"
        original = cache.key(crate)
        write(home / "config.toml", b'[build]\nrustflags = ["-Copt-level=1"]\n')
        modern = cache.key(crate)
        self.assertNotEqual(modern, original)
        write(home / "config", b'[build]\nrustflags = ["-Copt-level=2"]\n')
        legacy = cache.key(crate)
        self.assertNotEqual(legacy, modern)
        (home / "config.toml").unlink()
        self.assertEqual(cache.key(crate), legacy)

    def test_staged_ancestors_and_relative_cargo_home(self):
        base = "checkout/rust/target/rust-parity"
        crate = self.harness(f"{base}/harness.rust.test") / cache.CLIENT
        write(self.root / base / ".cargo/config.toml", b'[build]\nrustflags = ["-Copt-level=1"]\n')
        inherited = cache.key(crate)
        self.assertNotEqual(inherited, self.key)
        self.assertEqual(inherited, cache.key(cache.ROOT / cache.CLIENT))
        os.environ["CARGO_HOME"] = "local"
        write(crate / "local/config", b'[build]\nrustflags = ["-Copt-level=2"]\n')
        self.assertNotEqual(cache.key(crate), inherited)

    def test_moved_config_invalidates_lookup_and_staged_keys(self):
        target = cache.ROOT / "rust/target"
        staging = target / "rust-parity"
        checkout = cache.ROOT / cache.CLIENT
        staged = self.harness("checkout/rust/target/rust-parity/harness.rust.test") / cache.CLIENT
        config = target / ".cargo/config.toml"
        write(config, b'[build]\nrustc-wrapper = "./wrapper"\n')
        original = cache.key(checkout)
        self.assertEqual(cache.key(staged), original)

        moved = staging / ".cargo/config.toml"
        moved.parent.mkdir()
        config.rename(moved)
        self.assertNotEqual(cache.key(checkout), original)
        self.assertEqual(cache.key(staged), cache.key(checkout))

    def test_equivalent_checkout_configs_share_a_key(self):
        config = Path("rust/target/.cargo/config.toml")
        data = b'[build]\nrustc-wrapper = "./wrapper"\n'
        write(cache.ROOT / config, data)
        original = cache.key(cache.ROOT / cache.CLIENT)

        other = self.harness("another/checkout")
        write(other / config, data)
        with patch.object(cache, "ROOT", other):
            self.assertEqual(cache.key(other / cache.CLIENT), original)

    def test_distinct_cargo_home_paths_invalidate_key(self):
        data = b'[build]\nrustc-wrapper = "./wrapper"\n'
        crate = cache.ROOT / cache.CLIENT
        write(Path(os.environ["CARGO_HOME"]) / "config.toml", data)
        original = cache.key(crate)

        other = self.root / "other-cargo"
        write(other / "config.toml", data)
        with patch.dict(os.environ, CARGO_HOME=str(other)):
            self.assertNotEqual(cache.key(crate), original)

    def test_config_includes_disable_reuse(self):
        self.populate()
        work = self.harness("new")
        write(Path(os.environ["CARGO_HOME"]) / "config.toml", b'include = ["flags.toml"]\n')
        with self.assertRaisesRegex(ValueError, "includes"):
            cache.key(cache.ROOT / cache.CLIENT)
        cache.stage(self.payload, work, self.key)
        self.assertFalse((work / "target").exists())
        self.assertFalse((self.payload / "work").exists())

    def test_ambient_output_directories_do_not_select_cached_artifacts(self):
        shared = self.root / "shared"
        with patch.dict(os.environ, {"CARGO_BUILD_BUILD_DIR": str(shared), "CARGO_TARGET_DIR": str(shared)}):
            self.populate()
            work = self.harness("new")
            cache.stage(self.payload, work, self.key)
        self.assertTrue((work / self.build / self.dep).is_file())
        self.assertFalse(shared.exists())
        for name in ("CARGO_BUILD_BUILD_DIR", "CARGO_TARGET_DIR"):
            self.assertNotIn(name, self.compiler.call_args.kwargs["env"])

    def test_changed_inputs_invalidate_and_prevent_save(self):
        work = self.harness("new")
        crate = work / cache.CLIENT
        cache.stage(self.payload, work, "")
        for name in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET",
                     "CARGO_PROFILE_TEST_DEBUG", "RUNNER_ARCH", "GITHUB_REPOSITORY_ID"):
            with self.subTest(name=name), patch.dict(os.environ, {name: "changed"}):
                self.assertNotEqual(cache.key(crate), self.key)
        with patch("cargo_cache.subprocess.check_output", return_value="other compiler"):
            self.assertNotEqual(cache.key(crate), self.key)
        for name in cache.INPUTS:
            path = crate / name
            data = path.read_bytes()
            path.write_bytes(data + b"\n")
            self.assertNotEqual(cache.key(crate), self.key)
            with self.assertRaisesRegex(ValueError, "changed"):
                cache.save(self.payload, self.key)
            path.write_bytes(data)


if __name__ == "__main__":
    unittest.main()
