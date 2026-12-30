"""Exercise cache misses and hits without requiring a client build."""

import hashlib
import os
from pathlib import Path
import shutil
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
        compiler = patch("cargo_cache.subprocess.check_output", return_value="pinned")
        compiler.start()
        self.addCleanup(compiler.stop)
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
