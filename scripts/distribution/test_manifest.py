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


class NoticeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.workspace = Path(tmp.name) / "workspace"
        self.repo = Path(tmp.name) / "provider"
        self.adapter = self.repo / "crates" / "adapter"
        self.adapter.mkdir(parents=True)
        self.rev = "a" * 40
        self.git = f"git+https://example.org/provider?rev={self.rev}#{self.rev}"

    def crate(self, directory, source):
        return {
            "name": directory.name, "version": VERSION, "source": source,
            "manifest_path": str(directory / "Cargo.toml"),
        }

    def test_git_member_inherits_only_root_notices(self):
        (self.repo / "LICENSE").write_bytes(b"license")
        (self.repo / "NOTICE").write_bytes(b"shared")
        (self.adapter / "NOTICE").write_bytes(b"local")
        (self.repo / "src").mkdir()
        (self.repo / "src/NOTICE").write_bytes(b"provider only")
        (self.adapter / "src/unicode_tables").mkdir(parents=True)
        (self.adapter / "src/unicode_tables/LICENSE-UNICODE").write_bytes(b"unicode")
        packages = [self.crate(p, self.git) for p in (self.adapter, self.repo)]
        files = package.dependency_notices(packages, self.workspace)
        self.assertEqual(files, {
            f"licenses/provider-{VERSION}/LICENSE": b"license",
            f"licenses/provider-{VERSION}/NOTICE": b"shared",
            f"licenses/provider-{VERSION}/src/NOTICE": b"provider only",
            f"licenses/adapter-{VERSION}/LICENSE": b"license",
            f"licenses/adapter-{VERSION}/NOTICE": b"shared",
            f"licenses/adapter-{VERSION}/crates/adapter/NOTICE": b"local",
            f"licenses/adapter-{VERSION}/crates/adapter/src/unicode_tables/LICENSE-UNICODE": b"unicode",
        })

    def test_nested_license_does_not_replace_crate_license(self):
        (self.repo / "src").mkdir()
        (self.repo / "src/LICENSE-UNICODE").write_bytes(b"unicode")
        packages = [self.crate(self.repo, "registry+https://example.org/index")]
        with self.assertRaisesRegex(ValueError, "missing license"):
            package.dependency_notices(packages, self.workspace)

    def test_notice_alone_and_unrelated_licenses_do_not_qualify(self):
        (self.repo / "LICENSE").write_bytes(b"license")
        (self.adapter / "NOTICE").write_bytes(b"notice")
        registry = "registry+https://example.org/index"
        for parent, child in (
            (self.git, self.git.replace(self.rev, "b" * 40)),
            (registry, registry),
        ):
            packages = [self.crate(self.repo, parent), self.crate(self.adapter, child)]
            with self.subTest(source=child), self.assertRaisesRegex(ValueError, "missing license"):
                package.dependency_notices(packages, self.workspace)

    def test_source_directories_named_like_notices_are_ignored(self):
        (self.repo / "LICENSE").write_bytes(b"license")
        (self.repo / "src" / "Windows" / "LicenseProtection").mkdir(parents=True)
        (self.repo / "src" / "Copyrighted").mkdir()
        packages = [self.crate(self.repo, "registry+https://example.org/index")]
        self.assertEqual(
            package.dependency_notices(packages, self.workspace),
            {f"licenses/provider-{VERSION}/LICENSE": b"license"},
        )

    def test_source_symlinks_are_not_followed(self):
        (self.repo / "LICENSE").write_bytes(b"license")
        (self.adapter / "NOTICE").write_bytes(b"outside")
        packages = [self.crate(self.repo, "registry+https://example.org/index")]
        expected = {f"licenses/provider-{VERSION}/LICENSE": b"license"}
        src = self.repo / "src"
        src.symlink_to(self.adapter, target_is_directory=True)
        self.assertEqual(package.dependency_notices(packages, self.workspace), expected)
        src.unlink()
        src.mkdir()
        (src / "linked").symlink_to(self.adapter, target_is_directory=True)
        self.assertEqual(package.dependency_notices(packages, self.workspace), expected)
        (src / "NOTICE").symlink_to(self.adapter / "NOTICE")
        with self.assertRaisesRegex(ValueError, "regular notice file"):
            package.dependency_notices(packages, self.workspace)

    def test_rejects_empty_and_conflicting_license_files(self):
        other = self.repo.parent / "other" / self.repo.name
        other.mkdir(parents=True)
        (self.repo / "LICENSE").write_bytes(b"license")
        packages = [self.crate(self.repo, self.git), self.crate(other, "registry+https://example.org")]
        for data, error in ((b" ", "empty"), (b"different", "conflicting")):
            (other / "LICENSE").write_bytes(data)
            with self.subTest(data=data), self.assertRaisesRegex(ValueError, error):
                package.dependency_notices(packages, self.workspace)

    def test_rejects_external_paths_and_floating_or_mismatched_pins(self):
        (self.repo / "LICENSE").write_bytes(b"license")
        for source in (None, self.git.replace("?rev=", "?branch="), self.git[:-1] + "b"):
            with self.subTest(source=source), self.assertRaisesRegex(ValueError, "provider"):
                package.dependency_notices([self.crate(self.repo, source)], self.workspace)


class MirrorTests(unittest.TestCase):
    def test_rust_get_deck_and_runtime_are_required(self):
        root = "generator/resources/rust/src/http"
        files = {f"{root}/{side}/outputs.json": b"{}" for side in ("client", "models")}
        with self.assertRaisesRegex(ValueError, "missing output deck: .*get.json"):
            package.check_resources(files, "rust")
        files[f"{root}/client/get.json"] = b'{"variants":{"ureq.sync":[{"template":"ureq/runtime.rs"}]}}'
        with self.assertRaisesRegex(ValueError, "get.json: missing resource ureq/runtime.rs"):
            package.check_resources(files, "rust")
        files[f"{root}/client/ureq/runtime.rs"] = b"runtime"
        package.check_resources(files, "rust")

    def test_missing_changed_and_extra_provider_assets(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = root / "workspace"
            names = (
                "codegen-core", "http-rust", "http-rust-ureq", "http-python",
                "http-typescript", "jpa-java", "sql-python", "http-traits", "sql-traits",
            )
            packages = [
                {"name": f"smithplates-{name}", "manifest_path": str(root / name / "Cargo.toml")}
                for name in names
            ]

            def put(path, data=b"asset"):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)

            put(root / "http-rust-ureq/src/runtime.rs")
            put(workspace / "generator/resources/rust/src/http/client/ureq/runtime.rs")
            cases = [
                ("sql-traits/models/test.smithy", "traits/models/test.smithy"),
                ("jpa-java/templates/entity.askama", "generator/templates/entity.askama"),
            ]
            for suffix in (".txt", ".j2", ".askama"):
                path = f"resources/python/src/http/helper{suffix}"
                cases.append((f"http-python/{path}", f"generator/{path}"))
            for source, mirror in cases:
                with self.subTest(path=mirror):
                    put(root / source)
                    with self.assertRaisesRegex(ValueError, mirror):
                        package.check_mirrors(packages, workspace)
                    put(workspace / mirror, b"changed")
                    with self.assertRaisesRegex(ValueError, mirror):
                        package.check_mirrors(packages, workspace)
                    put(workspace / mirror)
                    package.check_mirrors(packages, workspace)
                    (root / source).unlink()
                    with self.assertRaisesRegex(ValueError, mirror):
                        package.check_mirrors(packages, workspace)
                    (workspace / mirror).unlink()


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
