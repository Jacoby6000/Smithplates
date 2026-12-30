import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import benchmark as bench
from reference import REVIEWED_SQL


class BenchmarkTest(unittest.TestCase):
    def setUp(self):
        bench.TARGET.mkdir(exist_ok=True, parents=True)
        scratch = tempfile.TemporaryDirectory(dir=bench.TARGET)
        self.addCleanup(scratch.cleanup)
        self.run_dir = Path(scratch.name)

    def test_samples_require_consistent_nonempty_success(self):
        first = {
            "exit": 0,
            "log_sha256": "log",
            "output": {"sha256": "one"},
            "ms": 1,
            "tree_kib": 100,
            "host_kib": 90,
            "children_kib": 15,
        }
        second = {**first, "ms": 3}
        self.assertEqual(bench.summarize([first, second])["ms"], {"min": 1, "median": 2, "max": 3})
        for change in [{"exit": 1}, {"output": {}}, {"output": {"sha256": "two"}}, {"log_sha256": "warning"}]:
            self.assertIsNone(bench.summarize([first, {**second, **change}]))
        log = self.run_dir / "build.log"
        log.touch()
        self.assertIsNone(bench.summarize([{**row, "log_sha256": bench.sha(log)} for row in (first, second)]))

    def test_local_git_attributes_cannot_change_pinned_inputs(self):
        attrs = self.run_dir / "attributes"
        attrs.write_text("*.smithy text eol=crlf\napi.smithy export-ignore\n")
        with patch.dict(
            os.environ, GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="core.attributesFile", GIT_CONFIG_VALUE_0=str(attrs)
        ):
            settings = bench.inputs(self.run_dir)
        self.assertEqual(bench.release_policy(self.run_dir, settings)["fixture_sha256"], bench.PETSTORE_SHA)

    def test_only_reviewed_unused_extension_on_pinned_fixture(self):
        settings = bench.inputs(self.run_dir)
        installed = self.run_dir / "rust/models"
        shutil.copytree(self.run_dir / "models", installed)

        def policy():
            return bench.release_policy(self.run_dir, settings)

        self.assertEqual(policy()["policy"], "exact")
        sql = installed / bench.SQL
        baseline = sql.read_bytes()
        reviewed = subprocess.check_output(
            ["git", "show", f"{REVIEWED_SQL}:rust/traits/models/{bench.SQL}"],
            cwd=bench.ROOT,
        )
        self.assertTrue(reviewed.startswith(baseline))
        sql.unlink()
        self.assertIn("error", policy())
        for data in (baseline[:-1], b" " + reviewed[1:], baseline + b"\n", reviewed + b"\n"):
            sql.write_bytes(data)
            self.assertIn("error", policy())
        sql.write_bytes(reviewed)
        self.assertEqual(policy()["policy"], "unused sqlManualMigration extension")
        self.assertEqual(sql.read_bytes(), reviewed)
        extra = installed / "extra.smithy"
        extra.touch()
        self.assertIn("error", policy())
        extra.unlink()
        http = installed / "smithplates.codegen.http.smithy"
        original = http.read_bytes()
        http.write_bytes(original + b"\n")
        self.assertIn("error", policy())
        http.write_bytes(original)
        settings["sql"]["migrationDiff"] = {}
        self.assertIn("error", policy())
        del settings["sql"]["migrationDiff"]
        (self.run_dir / "db/database.smithy").write_text("@sqlManualMigration")
        self.assertIn("error", policy())

    def test_maven_models_must_match_before_import(self):
        settings = bench.inputs(self.run_dir)
        shutil.copytree(self.run_dir / "models", self.run_dir / "rust/models")
        cache = self.run_dir / "maven"
        cache.mkdir()
        jar = cache / "traits.jar"
        with zipfile.ZipFile(jar, "w") as archive:
            archive.writestr("META-INF/smithy/manifest", bench.SQL + "\n")
            archive.writestr(f"META-INF/smithy/{bench.SQL}", b"changed")
        self.assertEqual(bench.maven_models([jar]), {bench.SQL: b"changed"})
        self.assertIn("error", bench.matched_inputs(self.run_dir, settings))
        self.assertFalse((self.run_dir / "imports").exists())

    def test_includes_child_rss_and_propagates_failure(self):
        script = (
            "import subprocess, sys; "
            "subprocess.run([sys.executable, '-c', 'import time; data=bytearray(32*1024**2); time.sleep(.1)']); "
            "sys.exit(7)"
        )
        sample = bench.measure([sys.executable, "-c", script], self.run_dir, os.environ)
        self.assertEqual(sample["exit"], 7)
        self.assertGreater(sample["children_kib"], 32 * 1024)
        self.assertGreaterEqual(sample["tree_kib"], sample["host_kib"])
        self.assertGreater(sample["tree_kib"], sample["children_kib"])
        self.assertLessEqual(sample["tree_kib"], sample["host_kib"] + sample["children_kib"])

    def paired_outputs(self):
        bench.inputs(self.run_dir)
        for target in ("scala", "rust"):
            directory = self.run_dir / f"combined-{target}-1"
            root = directory / "out/source/smithplates"
            root.mkdir(parents=True)
            (root / "model.py").write_text("x=1" if target == "scala" else "x = 1\n")
            count = 1 if target == "scala" else 0
            (directory / "build.log").write_text(
                f"SUCCESS\nSummary: Smithy built 1 projection(s), 1 plugin(s), and {count} artifacts\n"
            )
        keys = ["combined-host", "combined-scala", "combined-rust"]
        return {
            "cache_stable": True,
            "rounds": 2,
            "samples": {key: [{}, {}] for key in keys},
            "summary": {key: {"ms": {"median": 4 if key == "combined-scala" else 2}} for key in keys},
        }

    def test_output_comparison_covers_sql_and_normalizes_only_copies(self):
        report = self.paired_outputs()
        for target in ("scala", "rust"):
            root = self.run_dir / f"combined-{target}-1/out/source/smithplates"
            (root / "migration.sql").write_text(target)
            (root / target).touch()
        result = bench.evaluate("combined", report, bench.compare(self.run_dir, "combined"))
        self.assertFalse(result["eligible"])
        self.assertNotIn("scala_over_rust", result)
        self.assertEqual(result["raw"]["changed"], ["migration.sql", "model.py"])
        self.assertEqual(
            result["normalized"],
            {"missing": ["scala"], "extra": ["rust"], "changed": ["migration.sql"]},
        )
        original = self.run_dir / "combined-scala-1/out/source/smithplates/model.py"
        self.assertEqual(original.read_text(), "x=1")

    def test_diagnostic_only_difference_blocks_ratio(self):
        report = self.paired_outputs()
        log = self.run_dir / "combined-rust-1/build.log"
        log.write_text("warning: changed\n" + log.read_text())
        result = bench.evaluate("combined", report, bench.compare(self.run_dir, "combined"))
        self.assertIn("warning: changed", result["diagnostics"])
        self.assertFalse(any(result["normalized"].values()))
        self.assertFalse(result["eligible"])
        self.assertNotIn("scala_over_rust", result)

    def test_ruff_failure_preserves_raw_evidence(self):
        report = self.paired_outputs()
        (self.run_dir / "combined-rust-1/out/source/smithplates/model.py").write_text("x = (")
        result = bench.evaluate("combined", report, bench.compare(self.run_dir, "combined"))
        self.assertEqual(result["raw"]["changed"], ["model.py"])
        self.assertIn("ruff_error", result)
        self.assertFalse(result["eligible"])
        self.assertNotIn("scala_over_rust", result)

    def test_ratio_requires_complete_rows_and_stable_cache(self):
        report = self.paired_outputs()
        comparison = bench.compare(self.run_dir, "combined")
        result = bench.evaluate("combined", report, comparison)
        self.assertTrue(result["eligible"])
        self.assertEqual(result["scala_over_rust"], 2)
        for change in ({"rounds": 3}, {"cache_stable": False}, {"summary": {}}):
            result = bench.evaluate("combined", {**report, **change}, comparison)
            self.assertFalse(result["eligible"])
            self.assertNotIn("scala_over_rust", result)


if __name__ == "__main__":
    unittest.main()
