"""Exercise the release checks without building or executing a generator."""

import json
import tempfile
import unittest
from pathlib import Path

import assets
import manifest


VERSION = "1.2.3"
TARGET = manifest.TARGET


class ManifestTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name)
        self.inventory = self.directory / assets.INVENTORY
        self.path = self.directory / assets.MANIFEST
        files = {member: member.encode() for member in assets.members(TARGET).values()}
        assets.stage(self.directory, VERSION, TARGET, files)
        manifest.stage(self.directory, VERSION, TARGET)

    def verify(self):
        return manifest.verify(self.directory, VERSION, TARGET)

    def test_packaging_without_manifest_removes_previous_declarations(self):
        dist = self.directory / "dist"
        dist.mkdir()
        assets.publish(self.directory, dist, TARGET, include_manifest=True)
        manifest.verify(dist, VERSION, TARGET)
        changed = {member: b"new bytes" for member in assets.members(TARGET).values()}
        assets.stage(self.directory, VERSION, TARGET, changed)
        assets.publish(self.directory, dist, TARGET, include_manifest=False)
        assets.verify(dist, VERSION, TARGET)
        self.assertFalse((dist / assets.MANIFEST).exists())

    def test_only_inventory_files_are_declared(self):
        document = self.verify()
        plugin, = document["plugins"]
        self.assertEqual(plugin["protocol"], "smithy-run-v1")
        self.assertEqual(plugin["args"], ["--settings", "{settings}", "--output", "{output}"])
        self.assertEqual(list(plugin["targets"]), [TARGET])
        entries = [*document["models"], plugin["targets"][TARGET]]
        self.assertCountEqual([entry["asset"] for entry in entries], assets.members(TARGET))
        for entry in entries:
            self.assertEqual(set(entry), {"asset", "sha256"})

    def test_rejects_wrong_release_or_unsupported_target(self):
        with self.assertRaisesRegex(ValueError, "expected Smithplates"):
            manifest.stage(self.directory, "1.2.4", TARGET)
        with self.assertRaisesRegex(ValueError, "unsupported manifest target"):
            manifest.stage(self.directory, VERSION, "aarch64-unknown-linux-gnu")
        inventory = assets.read_json(self.inventory)
        inventory["version"] = "01.2.3"
        self.inventory.write_text(json.dumps(inventory))
        with self.assertRaisesRegex(ValueError, "version"):
            manifest.stage(self.directory, "01.2.3", TARGET)

    def test_missing_or_modified_assets(self):
        for name in assets.members(TARGET):
            path = self.directory / name
            original = path.read_bytes()
            path.unlink()
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "regular file"):
                manifest.stage(self.directory, VERSION, TARGET)
            path.write_bytes(b"!" + original[1:])
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "SHA-256"):
                self.verify()
            path.write_bytes(original)

    def test_rejects_wrong_size_even_with_valid_digest(self):
        inventory = assets.read_json(self.inventory)
        inventory["assets"][assets.MODELS[0]]["size"] += 1
        self.inventory.write_text(json.dumps(inventory))
        with self.assertRaisesRegex(ValueError, "byte size"):
            self.verify()

    def test_rejects_ambiguous_or_unexpected_metadata(self):
        original = self.path.read_text()
        self.path.write_text('{"version":"1.2.3",' + original[1:])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.verify()
        for change in (
            lambda d: d.update(version="1.2.4"),
            lambda d: d["models"].pop(),
            lambda d: d["models"][0].update(asset="../model.smithy"),
            lambda d: d["models"][0].update(size=4),
            lambda d: d["plugins"][0].update(args=["--help"]),
            lambda d: d["plugins"][0]["targets"][TARGET].update(sha256="0" * 64),
        ):
            document = json.loads(original)
            change(document)
            self.path.write_text(json.dumps(document))
            with self.subTest(document=document), self.assertRaises(ValueError):
                self.verify()


if __name__ == "__main__":
    unittest.main()
