"""Run with SMITHPLATES_BIN set to include the rollback drill."""

import io
import os
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import upgrade


class UpgradeTest(unittest.TestCase):
    def test_reviewed_files_require_both_digests_and_every_path(self):
        reference, candidate = upgrade.reviewed_outputs()
        self.assertEqual(len(reference), 107)
        self.assertEqual(reference.keys(), candidate.keys())
        self.assertEqual(sum(reference[p] != candidate[p] for p in reference), 27)
        self.assertNotEqual(reference[upgrade.OVERRIDE], candidate[upgrade.OVERRIDE])
        for expected in (reference, candidate):
            upgrade.compare(expected, expected.copy(), "unchanged")
            for path in expected:
                with self.subTest(path=path):
                    actual = expected.copy()
                    del actual[path]
                    with self.assertRaisesRegex(ValueError, r"missing=\['"):
                        upgrade.compare(expected, actual, "missing file")
                    actual[path] = "0" * 64
                    with self.assertRaisesRegex(ValueError, r"changed=\['"):
                        upgrade.compare(expected, actual, "changed byte")
            with self.assertRaisesRegex(ValueError, r"extra=\['"):
                upgrade.compare(expected, {**expected, "other.py": "0" * 64}, "extra file")

    def test_server_migration_is_limited_to_two_pinned_files(self):
        with tempfile.TemporaryDirectory() as run:
            project = upgrade.stage(Path(run))
            original = upgrade.manifest(project)
            server = Path(run) / "candidate"
            shutil.copytree(project / "src/server", server)
            before = upgrade.manifest(server)
            upgrade.migrate_server(server)
            after = upgrade.manifest(server)
            self.assertEqual(before.keys(), after.keys())
            self.assertEqual({p for p in before if before[p] != after[p]}, {"database.py", "repository_service.py"})
            self.assertEqual(upgrade.manifest(project), original)
            with self.assertRaisesRegex(ValueError, "Unexpected original server file"):
                upgrade.migrate_server(server)

    def test_raw_rollback_rejects_whitespace_before_formatting(self):
        with tempfile.TemporaryDirectory() as run:
            project = Path(run)
            output = project / "build/rollback/source/smithplates"
            output.mkdir(parents=True)
            model = output / "model.py"
            model.write_text("x = 1\n")
            reference = upgrade.manifest(output)
            model.write_text("x=1\n")
            with self.assertRaisesRegex(ValueError, r"raw rollback: .*changed=.*model\.py"):
                upgrade.exercise(project, output, os.environ, reference, raw_reference=reference)
            self.assertEqual(model.read_text(), "x=1\n")

    def test_invalid_template_cannot_publish_even_an_empty_file(self):
        with tempfile.TemporaryDirectory() as run:
            fake = (
                "from pathlib import Path\n"
                "root = Path('build/invalid/source/smithplates')\n"
                "root.mkdir(parents=True)\n"
                "(root / 'partial.py').touch()\n"
                "raise SystemExit('missing_field')"
            )
            with self.assertRaisesRegex(RuntimeError, "Unexpected Smithy result"):
                upgrade.build(Path(run), [sys.executable, "-c", fake], os.environ, "invalid")

    @unittest.skipUnless(os.environ.get("SMITHPLATES_BIN"), "set SMITHPLATES_BIN for the full failure drill")
    def test_candidate_drift_fails_after_rollback(self):
        with tempfile.TemporaryDirectory() as run:
            fixtures = Path(run) / "fixtures"
            shutil.copytree(upgrade.HERE, fixtures)
            with (fixtures / "custom/routes.askama").open("a") as stream:
                stream.write("# unreviewed change\n")
            log = io.StringIO()
            with (
                patch.object(upgrade, "HERE", fixtures),
                redirect_stdout(log),
                self.assertRaisesRegex(ValueError, r"candidate: .*changed=.*apis/__init__\.py"),
            ):
                upgrade.main([])
            print(log.getvalue())
            self.assertIn("Rollback restored all 107 files byte-for-byte.", log.getvalue())
            self.assertNotIn("Migration passed", log.getvalue())


if __name__ == "__main__":
    unittest.main()
