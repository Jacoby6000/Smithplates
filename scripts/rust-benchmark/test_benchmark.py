import os
from pathlib import Path
import sys
import tempfile
import unittest

import benchmark as bench


class BenchmarkTest(unittest.TestCase):
    def setUp(self):
        bench.TARGET.mkdir(exist_ok=True, parents=True)
        scratch = tempfile.TemporaryDirectory(dir=bench.TARGET)
        self.addCleanup(scratch.cleanup)
        self.run_dir = Path(scratch.name)

    def test_samples_require_consistent_nonempty_success(self):
        first = {
            "exit": 0,
            "output": {"sha256": "one"},
            "ms": 1,
            "tree_kib": 100,
            "host_kib": 90,
            "children_kib": 15,
        }
        second = {**first, "ms": 3}
        self.assertEqual(bench.summarize([first, second])["ms"], {"min": 1, "median": 2, "max": 3})
        for change in [{"exit": 1}, {"output": {}}, {"output": {"sha256": "two"}}]:
            self.assertIsNone(bench.summarize([first, {**second, **change}]))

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

    def test_output_comparison_covers_sql_and_normalizes_only_copies(self):
        bench.inputs(self.run_dir)
        for target in ("scala", "rust"):
            root = self.run_dir / f"combined-{target}-1/out/source/smithplates"
            root.mkdir(parents=True)
            (root / "model.py").write_text("x=1" if target == "scala" else "x = 1\n")
            (root / "migration.sql").write_text(target)
            (root / target).touch()
        self.assertEqual(
            bench.compare(self.run_dir, "combined"),
            {"missing": ["scala"], "extra": ["rust"], "changed": ["migration.sql"]},
        )
        original = self.run_dir / "combined-scala-1/out/source/smithplates/model.py"
        self.assertEqual(original.read_text(), "x=1")


if __name__ == "__main__":
    unittest.main()
