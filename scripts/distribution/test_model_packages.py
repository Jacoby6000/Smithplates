#!/usr/bin/env python3
"""Test the staged feature-core model package fixture and provider generation."""

import copy
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_packages as fixture  # noqa: E402


VERSION = "0.1.0"
CANONICAL = fixture.ROOT / "rust/traits/models"
ALL_MODELS = (
    *fixture.FEATURES["http"]["models"],
    *fixture.FEATURES["sql"]["models"],
)


def json_bytes(document: dict) -> bytes:
    return (json.dumps(document, indent=2, sort_keys=True) + "\n").encode("utf-8")


def stage_package(
    directory: Path,
    feature: str,
    *,
    version: str = VERSION,
    models: dict[str, bytes] | None = None,
) -> Path:
    spec = fixture.FEATURES[feature]
    names = spec["models"]
    if models is None:
        models = {name: (CANONICAL / name).read_bytes() for name in names}
    directory.mkdir(parents=True)
    for name in names:
        if name in models:
            (directory / name).write_bytes(models[name])
    assets = {}
    for name in names:
        data = (directory / name).read_bytes()
        assets[name] = {
            "sha256": hashlib.sha256(data).hexdigest(),
            "size": len(data),
        }
    inventory = {
        "schemaVersion": 1,
        "feature": feature,
        "version": version,
        "assets": assets,
    }
    manifest = {
        "schemaVersion": 1,
        "name": spec["name"],
        "feature": feature,
        "version": version,
        "models": [{"asset": name, **assets[name]} for name in names],
    }
    (directory / fixture.INVENTORY).write_bytes(json_bytes(inventory))
    (directory / fixture.MANIFEST).write_bytes(json_bytes(manifest))
    return directory


class ModelPackageFixtureTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.http = stage_package(self.root / "http", "http")
        self.sql = stage_package(self.root / "sql", "sql")

    def test_loads_all_five_models_and_generates_all_providers(self):
        models = fixture.load_packages(self.http, self.sql)
        self.assertEqual(set(models), set(ALL_MODELS))
        self.assertEqual(len(models), 5)
        for name in ALL_MODELS:
            self.assertEqual(models[name], (CANONICAL / name).read_bytes())
        output = self.root / "output"
        result = fixture.run_provider_generation(self.http, self.sql, output)
        self.assertEqual(result["version"], VERSION)
        self.assertEqual(result["models"], sorted(ALL_MODELS))
        expected = {
            "http-python/src/example/item.py",
            "http-typescript/src/example/item.ts",
            "http-rust/src/generated/models.rs",
            "sql-python/sql/example/models/inventory_models.py",
            "jpa-java/src/generated/example/Item.java",
        }
        self.assertTrue(expected.issubset(set(result["files"])), result["files"])
        self.assertIn(
            "class Item", (output / "http-python/src/example/item.py").read_text()
        )
        self.assertIn(
            "class Item",
            (output / "sql-python/sql/example/models/inventory_models.py").read_text(),
        )
        self.assertIn(
            "public class Item", (output / "jpa-java/src/generated/example/Item.java").read_text()
        )
        self.assertIn(
            "pub struct Item",
            (output / "http-rust/src/generated/models.rs").read_text(),
        )

    def test_rejects_missing_extra_renamed_and_tampered_packages(self):
        def fresh(name):
            base = self.root / name
            http = stage_package(base / "http", "http")
            sql = stage_package(base / "sql", "sql")
            return http, sql

        cases = []
        http, sql = fresh("missing")
        (http / fixture.FEATURES["http"]["models"][0]).unlink()
        cases.append((http, sql, "unexpected or missing"))

        http, sql = fresh("extra")
        (http / "extra.smithy").write_bytes(b"extra")
        cases.append((http, sql, "unexpected or missing"))

        http, sql = fresh("junk")
        (sql / "other.txt").write_bytes(b"junk")
        cases.append((http, sql, "unexpected or missing"))

        http, sql = fresh("renamed")
        name = fixture.FEATURES["http"]["models"][0]
        (http / name).rename(http / "renamed.smithy")
        cases.append((http, sql, "unexpected or missing"))

        http, sql = fresh("tampered")
        name = fixture.FEATURES["http"]["models"][-1]
        data = (http / name).read_bytes()
        (http / name).write_bytes(bytes([data[0] ^ 1]) + data[1:])
        cases.append((http, sql, "SHA-256 or byte size"))

        http, sql = fresh("manifest-tampered")
        manifest = http / fixture.MANIFEST
        document = json.loads(manifest.read_text())
        document["models"][0]["sha256"] = "0" * 64
        manifest.write_bytes(json_bytes(document))
        cases.append((http, sql, "SHA-256 or byte size"))

        http, sql = fresh("duplicate")
        manifest = http / fixture.MANIFEST
        original = manifest.read_text()
        manifest.write_text('{"schemaVersion":1,' + original[1:])
        cases.append((http, sql, "duplicate JSON key"))

        http, sql = fresh("unsafe")
        manifest = http / fixture.MANIFEST
        document = json.loads(manifest.read_text())
        document["models"][0]["asset"] = "../model.smithy"
        manifest.write_bytes(json_bytes(document))
        cases.append((http, sql, "unsafe or non-canonical"))

        http, sql = fresh("schema")
        manifest = http / fixture.MANIFEST
        document = json.loads(manifest.read_text())
        document["schemaVersion"] = True
        manifest.write_bytes(json_bytes(document))
        cases.append((http, sql, "unsupported schemaVersion"))

        http, sql = fresh("version")
        manifest = http / fixture.MANIFEST
        document = json.loads(manifest.read_text())
        document["version"] = "0.1.1"
        manifest.write_bytes(json_bytes(document))
        cases.append((http, sql, "version differs"))

        http, sql = fresh("mismatch")
        manifest = sql / fixture.MANIFEST
        document = json.loads(manifest.read_text())
        document["version"] = "0.1.1"
        manifest.write_bytes(json_bytes(document))
        inventory = sql / fixture.INVENTORY
        entry = json.loads(inventory.read_text())
        entry["version"] = "0.1.1"
        inventory.write_bytes(json_bytes(entry))
        cases.append((http, sql, "versions differ"))

        http, sql = fresh("rehash")
        name = fixture.FEATURES["sql"]["models"][-1]
        data = (sql / name).read_bytes() + b"\n"
        (sql / name).write_bytes(data)
        for metadata in (fixture.INVENTORY, fixture.MANIFEST):
            path = sql / metadata
            document = json.loads(path.read_text())
            if metadata == fixture.INVENTORY:
                document["assets"][name] = {
                    "sha256": hashlib.sha256(data).hexdigest(),
                    "size": len(data),
                }
            else:
                for item in document["models"]:
                    if item["asset"] == name:
                        item["sha256"] = hashlib.sha256(data).hexdigest()
                        item["size"] = len(data)
            path.write_bytes(json_bytes(document))
        cases.append((http, sql, "canonical model bytes"))

        for http, sql, message in cases:
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                fixture.load_packages(http, sql)
        output = self.root / "never-generated"
        with self.assertRaises(ValueError):
            fixture.run_provider_generation(*cases[4][:2], output)
        self.assertFalse(output.exists())

    def test_manifest_schema_rejects_wrong_package_shape(self):
        manifest = json.loads((self.http / fixture.MANIFEST).read_text())
        fixture.validate_manifest(manifest, "http", VERSION)
        for mutate in (
            lambda d: d.pop("models"),
            lambda d: d.update(name="wrong"),
            lambda d: d.update(feature="sql"),
            lambda d: d.update(extra="field"),
            lambda d: d["models"].pop(),
            lambda d: d["models"].append(copy.deepcopy(d["models"][0])),
            lambda d: d["models"][0].pop("size"),
            lambda d: d["models"][0].update(size=True),
            lambda d: d["models"][0].update(sha256="A" * 64),
        ):
            document = copy.deepcopy(manifest)
            mutate(document)
            with self.subTest(document=document), self.assertRaises(ValueError):
                fixture.validate_manifest(document, "http", VERSION)
        inventory = json.loads((self.http / fixture.INVENTORY).read_text())
        fixture.validate_inventory(inventory, "http", VERSION)
        for mutate in (
            lambda d: d.pop("assets"),
            lambda d: d.update(feature="sql"),
            lambda d: d.update(version="bad"),
            lambda d: d["assets"].pop(next(iter(d["assets"]))),
            lambda d: d["assets"][next(iter(d["assets"]))].update(size=True),
        ):
            document = copy.deepcopy(inventory)
            mutate(document)
            with self.subTest(document=document), self.assertRaises(ValueError):
                fixture.validate_inventory(document, "http", VERSION)


if __name__ == "__main__":
    unittest.main()
