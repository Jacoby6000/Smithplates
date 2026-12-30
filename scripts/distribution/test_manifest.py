"""Exercise the release checks without building or executing a generator."""

import json
import tempfile
import unittest
from pathlib import Path

import assets
import manifest
import package


VERSION = "1.2.3"
TARGET = manifest.TARGET


class NativeTests(unittest.TestCase):
    def test_native_names_and_manifest_boundary(self):
        for target in assets.NATIVE_TARGETS:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp)
                suffix = ".exe" if target == "x86_64-pc-windows-msvc" else ""
                flat = f"smithplates-{target}{suffix}"
                member = f"bin/smithplates{suffix}"
                files = {f"models/{name}": name.encode() for name in assets.MODELS}
                files[member] = b"cli"
                assets.stage(directory, VERSION, target, files)
                inventory = assets.verify(directory, VERSION, target)
                self.assertEqual(inventory["assets"][flat], assets.integrity(b"cli"))
                if target != TARGET:
                    with self.assertRaisesRegex(ValueError, "unsupported manifest target"):
                        manifest.stage(directory, VERSION, target)
                (directory / flat).write_bytes(b"bad")
                with self.assertRaisesRegex(ValueError, "SHA-256"):
                    assets.verify(directory, VERSION, target)

    def test_rejects_wrong_host_or_attempt_to_keep_candidate_build(self):
        windows = "x86_64-pc-windows-msvc"
        with self.assertRaisesRegex(ValueError, "expected native target"):
            package.check_target(TARGET, windows, "X64")
        with self.assertRaisesRegex(ValueError, "dry-run target only"):
            package.check_target(windows, None, "X64")
        with self.assertRaisesRegex(ValueError, "native X64 runner"):
            package.check_target(windows, windows, "ARM64")
        with self.assertRaisesRegex(ValueError, "unsupported native target"):
            package.check_target("x86_64-unknown-linux-musl", None, None)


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

    def test_discovery_metadata(self):
        document = self.verify()
        self.assertEqual(document["languages"], ["java", "python", "rust", "typescript"])
        self.assertEqual(document["keywords"], ["http", "jpa", "sql"])
        self.assertEqual(
            document["documentation"],
            "https://github.com/Smithplates/Smithplates/blob/main/docs/usage/README.md",
        )
        self.assertIn("JPA entities", document["description"])

    def test_release_and_plugin_contract(self):
        document = self.verify()
        self.assertEqual(document["schemaVersion"], 1)
        self.assertEqual(document["version"], VERSION)
        self.assertEqual([model["asset"] for model in document["models"]], [
            "smithplates.codegen.http.client-bindings.smithy",
            "smithplates.codegen.http.model-policies.smithy",
            "smithplates.codegen.http.smithy",
            "smithplates.codegen.sql.service.smithy",
            "smithplates.codegen.sql.smithy",
        ])
        plugin, = document["plugins"]
        self.assertEqual(plugin["name"], "smithplates")
        self.assertEqual(plugin["protocol"], "smithy-run-v1")
        self.assertEqual(plugin["args"], ["--settings", "{settings}", "--output", "{output}"])
        self.assertEqual(list(plugin["targets"]), ["x86_64-unknown-linux-gnu"])
        entries = [*document["models"], plugin["targets"][TARGET]]
        self.assertEqual(plugin["targets"][TARGET]["asset"], assets.standalone(TARGET))
        inventory = assets.read_json(self.inventory)["assets"]
        for entry in entries:
            self.assertEqual(set(entry), {"asset", "sha256"})
            self.assertEqual(entry["sha256"], inventory[entry["asset"]]["sha256"])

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
            lambda d: d.pop("languages"),
            lambda d: d.update(keywords=[]),
            lambda d: d.pop("documentation"),
            lambda d: d.update(version="1.2.4"),
            lambda d: d["models"].pop(),
            lambda d: d["models"][0].update(asset="../model.smithy"),
            lambda d: d["models"][0].update(size=4),
            lambda d: d["plugins"][0].update(args=["--help"]),
            lambda d: d["plugins"][0]["targets"][TARGET].update(sha256="0" * 64),
            lambda d: d["plugins"][0]["targets"].update(
                {"aarch64-unknown-linux-gnu": d["plugins"][0]["targets"][TARGET]}
            ),
        ):
            document = json.loads(original)
            change(document)
            self.path.write_text(json.dumps(document))
            with self.subTest(document=document), self.assertRaises(ValueError):
                self.verify()


if __name__ == "__main__":
    unittest.main()
