"""Exercise the release checks without building or executing a generator."""

import copy
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import assets
import manifest
import model_packages as model_fixture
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

    def test_python_provider_telemetry_decks_are_required(self):
        root = "generator/resources/python/src"
        directories = (
            "http/client", "http/models", "http/server", "http/telemetry",
            "db", "db/migrations", "db/telemetry",
        )
        files = {f"{root}/{directory}/outputs.json": b"{}" for directory in directories}
        package.check_resources(files, "python")
        for directory in ("http/telemetry", "db/telemetry"):
            missing = dict(files)
            del missing[f"{root}/{directory}/outputs.json"]
            with self.subTest(directory=directory), self.assertRaisesRegex(
                ValueError, f"missing output deck: .*{directory}/outputs.json"
            ):
                package.check_resources(missing, "python")
        stale = dict(files)
        del stale[f"{root}/http/telemetry/outputs.json"]
        stale[f"{root}/telemetry/outputs.json"] = b"{}"
        with self.assertRaisesRegex(ValueError, "missing output deck: .*http/telemetry/outputs.json"):
            package.check_resources(stale, "python")

    def test_provider_owned_telemetry_mirrors_and_stale_paths(self):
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
                (
                    "http-python/resources/python/src/http/telemetry/_otel.py",
                    "generator/resources/python/src/http/telemetry/_otel.py",
                ),
                (
                    "sql-python/resources/python/src/db/telemetry/outputs.json",
                    "generator/resources/python/src/db/telemetry/outputs.json",
                ),
            ]
            for source, mirror in cases:
                with self.subTest(path=mirror):
                    put(root / source)
                    put(workspace / mirror)
                    package.check_mirrors(packages, workspace)
                    (root / source).unlink()
                    with self.assertRaisesRegex(ValueError, mirror):
                        package.check_mirrors(packages, workspace)
                    (workspace / mirror).unlink()

            stale = workspace / "generator/resources/python/src/telemetry/_otel.py"
            put(stale)
            with self.assertRaisesRegex(ValueError, "stale provider mirror: .*src/telemetry/_otel.py"):
                package.check_mirrors(packages, workspace)
            stale.unlink()
            core = root / "codegen-core/resources/python/src/telemetry/_otel.py"
            put(core)
            with self.assertRaisesRegex(ValueError, "belongs in its language provider"):
                package.check_mirrors(packages, workspace)
            core.unlink()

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
        self.assertNotIn("docsDir", document["plugins"][0])
        self.assertEqual(document["languages"], ["java", "python", "rust", "typescript"])
        self.assertEqual(document["keywords"], ["http", "jpa", "sql"])
        self.assertEqual(
            document["documentation"],
            "https://github.com/Smithplates/Smithplates/blob/main/docs/usage/README.md",
        )
        self.assertIn("JPA entities", document["description"])

    def test_docs_dir_preserves_spelling_and_only_changes_the_plugin(self):
        original = self.path.read_bytes()
        inventory = self.inventory.read_bytes()
        document = self.verify()
        limit = "/".join(("a" * 100, "B" * 100, "c" * 38))
        for value in ("docs/http/", "_Guides/v1.2-alpha", "a/" * 12, limit, limit + "/"):
            with self.subTest(value=value):
                manifest.stage(self.directory, VERSION, TARGET, docs_dir=value)
                document["plugins"][0]["docsDir"] = value
                self.assertEqual(self.verify(), document)
                self.assertEqual(self.inventory.read_bytes(), inventory)
        manifest.stage(self.directory, VERSION, TARGET)
        self.assertEqual(self.path.read_bytes(), original)

    def test_docs_dir_validation_on_supplied_manifests(self):
        document = self.verify()
        for value in (
            None, False, 1, [], {}, "", " ", "/", "/docs", "C:/docs", r"docs\http",
            "https://example.org/docs", ".", "..", "docs/./http", "docs/../http",
            "docs//http", "docs//", "docs/./", "docs/%2e", "docs/guide#part", "docs\n",
            "docs/é", "docs/.hidden", "docs/-guide", "docs./http", "docs/CON.txt",
            "aux", "Com1/docs", "docs/lpt9/", "a" * 101, "a/" * 13,
            "/".join(("a" * 100, "b" * 100, "c" * 39)),
        ):
            document["plugins"][0]["docsDir"] = value
            self.path.write_text(json.dumps(document))
            with self.subTest(value=value), self.assertRaisesRegex(ValueError, "docsDir"):
                self.verify()
        with self.assertRaisesRegex(ValueError, "docsDir"):
            manifest.stage(self.directory, VERSION, TARGET, docs_dir="")

    def test_docs_dir_is_per_plugin_and_requires_attribution(self):
        document = self.verify()
        first = document["plugins"][0] | {"name": "report", "docsDir": "docs/http/"}
        second = document["plugins"][0] | {"name": "summary"}
        document["plugins"] = [first, second]
        manifest.validate(document)
        second["docsDir"] = "docs/sql"
        manifest.validate(document)
        self.path.write_text(json.dumps(document))
        with self.assertRaisesRegex(ValueError, "expected Smithplates"):
            self.verify()
        for change in (
            lambda d: d.pop("license"),
            lambda d: d.update(license=" "),
            lambda d: d.update(authors=[" "]),
            lambda d: d.update(version="1" * 97 + ".2.3"),
            lambda d: d["plugins"][0].update(name="a" * 101),
            lambda d: d["plugins"][0].update(name="nul.txt"),
            lambda d: d["plugins"][1].update(name="REPORT"),
            lambda d: d["plugins"][1].update(docsDir="Docs/sql"),
            lambda d: d["plugins"][1].update(docsDir="docs/HTTP"),
        ):
            invalid = copy.deepcopy(document)
            change(invalid)
            with self.subTest(document=invalid), self.assertRaises(ValueError):
                manifest.validate(invalid)
        document.pop("plugins")
        document.pop("license")
        manifest.validate(document)
        document["docsDir"] = "docs/"
        with self.assertRaises(ValueError):
            manifest.validate(document)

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
        manifest.stage(self.directory, VERSION, TARGET, docs_dir="docs/http/")
        original = self.path.read_text()
        self.path.write_text('{"version":"1.2.3",' + original[1:])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.verify()
        for change in (
            lambda d: d.update(docsDir="docs/http/"),
            lambda d: d.update(docs={}),
            lambda d: d["plugins"][0].update(docsUrl="https://example.org"),
            lambda d: d["plugins"][0].update(before=["other"]),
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


class ModelPackageMirrorParityTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.canonical = model_fixture.ROOT / "rust/traits/models"
        self.version = model_fixture.repo_version()

    def fresh_packages(self, name: str):
        base = self.root / name
        http = model_fixture.stage_package(
            base / "http",
            "http",
            version=self.version,
            canonical_dir=self.canonical,
        )
        sql = model_fixture.stage_package(
            base / "sql",
            "sql",
            version=self.version,
            canonical_dir=self.canonical,
        )
        return http, sql

    def stage_distribution(self, name: str, *, models=None) -> Path:
        directory = self.root / name
        directory.mkdir()
        if models is None:
            models = {
                model: (self.canonical / model).read_bytes()
                for model in model_fixture.MODEL_ORDER
            }
        files = {f"models/{model}": data for model, data in models.items()}
        files["bin/smithplates"] = b"cli"
        assets.stage(directory, self.version, TARGET, files)
        manifest.stage(directory, self.version, TARGET)
        return directory

    def rewrite(self, path: Path, document: dict) -> None:
        path.write_bytes(model_fixture.json_bytes(document))

    def test_distribution_matches_feature_core_packages_mirror_and_manifest_order(self):
        http, sql = self.fresh_packages("packages")
        distribution = self.stage_distribution("distribution")
        result = model_fixture.verify_distribution_models(
            distribution,
            http,
            sql,
            version=self.version,
            target=TARGET,
        )
        self.assertEqual(result["version"], self.version)
        entries = result["entries"]
        names = [entry["asset"] for entry in entries]
        self.assertEqual(names, list(model_fixture.MODEL_ORDER))
        self.assertEqual(names, list(assets.MODELS))
        self.assertEqual(
            sorted(path.name for path in self.canonical.iterdir()), names
        )
        document = manifest.verify(distribution, self.version, TARGET)
        self.assertEqual(
            [entry["asset"] for entry in document["models"]], names
        )
        inventory = assets.verify(distribution, self.version, TARGET)
        for entry in entries:
            name = entry["asset"]
            data = (self.canonical / name).read_bytes()
            expected = {
                "asset": name,
                "sha256": hashlib.sha256(data).hexdigest(),
                "size": len(data),
            }
            self.assertEqual(entry, expected)
            self.assertEqual(
                document["models"][names.index(name)],
                {"asset": name, "sha256": expected["sha256"]},
            )
            self.assertEqual(
                inventory["assets"][name],
                {"sha256": expected["sha256"], "size": expected["size"]},
            )
            self.assertEqual((distribution / name).read_bytes(), data)
        for feature, directory in (("http", http), ("sql", sql)):
            package_manifest = model_fixture.verify_package(
                directory, feature, version=self.version, verify_canonical=True
            )
            self.assertEqual(
                [entry["asset"] for entry in package_manifest["models"]],
                list(model_fixture.FEATURES[feature]["models"]),
            )

    def test_rejects_missing_duplicate_extra_renamed_and_tampered_distribution_models(self):
        def fresh(name):
            http, sql = self.fresh_packages(f"pkg-{name}")
            return http, sql, self.stage_distribution(f"dist-{name}")

        cases = []

        http, sql, dist = fresh("missing-file")
        (dist / model_fixture.MODEL_ORDER[0]).unlink()
        cases.append((dist, http, sql, "unexpected, missing or reordered model files"))

        http, sql, dist = fresh("extra-file")
        (dist / "extra.smithy").write_bytes(b"extra")
        cases.append((dist, http, sql, "unexpected, missing or reordered model files"))

        http, sql, dist = fresh("renamed-file")
        (dist / model_fixture.MODEL_ORDER[0]).rename(dist / "renamed.smithy")
        cases.append((dist, http, sql, "unexpected, missing or reordered model files"))

        http, sql, dist = fresh("symlink-file")
        target = dist / model_fixture.MODEL_ORDER[0]
        target.unlink()
        target.symlink_to(dist / model_fixture.MODEL_ORDER[1])
        cases.append((dist, http, sql, "regular distribution model file"))

        http, sql, dist = fresh("altered-file")
        name = model_fixture.MODEL_ORDER[-1]
        data = (dist / name).read_bytes()
        (dist / name).write_bytes(bytes([data[0] ^ 1]) + data[1:])
        cases.append(
            (dist, http, sql, "distribution model differs from canonical package bytes")
        )

        http, sql, dist = fresh("rehashed-file")
        name = model_fixture.MODEL_ORDER[-1]
        data = (dist / name).read_bytes() + b"\n"
        (dist / name).write_bytes(data)
        inventory = dist / assets.INVENTORY
        document = json.loads(inventory.read_text())
        document["assets"][name] = {
            "sha256": hashlib.sha256(data).hexdigest(),
            "size": len(data),
        }
        self.rewrite(inventory, document)
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        for item in document["models"]:
            if item["asset"] == name:
                item["sha256"] = hashlib.sha256(data).hexdigest()
        self.rewrite(path, document)
        cases.append((dist, http, sql, "wrong SHA-256 or byte size"))

        http, sql, dist = fresh("inventory-size")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        name = model_fixture.MODEL_ORDER[0]
        document["assets"][name]["size"] += 1
        self.rewrite(path, document)
        cases.append((dist, http, sql, "wrong SHA-256 or byte size"))

        http, sql, dist = fresh("inventory-sha")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        name = model_fixture.MODEL_ORDER[0]
        document["assets"][name]["sha256"] = "0" * 64
        self.rewrite(path, document)
        cases.append((dist, http, sql, "wrong SHA-256 or byte size"))

        http, sql, dist = fresh("inventory-extra")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        document["assets"]["extra.smithy"] = document["assets"][
            model_fixture.MODEL_ORDER[0]
        ]
        self.rewrite(path, document)
        cases.append(
            (dist, http, sql, "unexpected, missing or reordered model assets")
        )

        http, sql, dist = fresh("inventory-missing")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        document["assets"].pop(model_fixture.MODEL_ORDER[0])
        self.rewrite(path, document)
        cases.append(
            (dist, http, sql, "unexpected, missing or reordered model assets")
        )

        http, sql, dist = fresh("inventory-renamed")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        name = model_fixture.MODEL_ORDER[0]
        document["assets"]["renamed.smithy"] = document["assets"].pop(name)
        self.rewrite(path, document)
        cases.append(
            (dist, http, sql, "unexpected, missing or reordered model assets")
        )

        http, sql, dist = fresh("inventory-reordered")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        name = model_fixture.MODEL_ORDER[0]
        reordered = {
            key: value
            for key, value in document["assets"].items()
            if key != name
        }
        reordered[name] = document["assets"][name]
        document["assets"] = reordered
        path.write_text(json.dumps(document))
        cases.append(
            (dist, http, sql, "unexpected, missing or reordered model assets")
        )

        http, sql, dist = fresh("inventory-version")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        document["version"] = "9.9.9"
        self.rewrite(path, document)
        cases.append((dist, http, sql, f"expected version {self.version}"))

        http, sql, dist = fresh("inventory-target")
        path = dist / assets.INVENTORY
        document = json.loads(path.read_text())
        document["target"] = "aarch64-unknown-linux-gnu"
        self.rewrite(path, document)
        cases.append((dist, http, sql, f"expected target {TARGET}"))

        http, sql, dist = fresh("inventory-duplicate-key")
        path = dist / assets.INVENTORY
        original = path.read_text()
        path.write_text('{"version":"' + self.version + '",' + original[1:])
        cases.append((dist, http, sql, "duplicate JSON key"))

        http, sql, dist = fresh("manifest-missing")
        (dist / assets.MANIFEST).unlink()
        cases.append((dist, http, sql, "missing distribution manifest"))

        http, sql, dist = fresh("manifest-missing-model")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"].pop()
        self.rewrite(path, document)
        cases.append((dist, http, sql, "expected exactly the canonical model set"))

        http, sql, dist = fresh("manifest-duplicate-model")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"][1] = copy.deepcopy(document["models"][0])
        self.rewrite(path, document)
        cases.append((dist, http, sql, "models must be exactly"))

        http, sql, dist = fresh("manifest-extra-model")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"].append(copy.deepcopy(document["models"][0]))
        self.rewrite(path, document)
        cases.append((dist, http, sql, "expected exactly the canonical model set"))

        http, sql, dist = fresh("manifest-renamed-model")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"][0]["asset"] = "renamed.smithy"
        self.rewrite(path, document)
        cases.append((dist, http, sql, "models must be exactly"))

        http, sql, dist = fresh("manifest-reordered-model")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"][0], document["models"][1] = (
            document["models"][1],
            document["models"][0],
        )
        self.rewrite(path, document)
        cases.append((dist, http, sql, "models must be exactly"))

        http, sql, dist = fresh("manifest-sha")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["models"][0]["sha256"] = "0" * 64
        self.rewrite(path, document)
        cases.append(
            (dist, http, sql, "SHA-256 differs from canonical package")
        )

        http, sql, dist = fresh("manifest-schema")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["schemaVersion"] = True
        self.rewrite(path, document)
        cases.append((dist, http, sql, "unsupported schemaVersion"))

        http, sql, dist = fresh("manifest-version")
        path = dist / assets.MANIFEST
        document = json.loads(path.read_text())
        document["version"] = "9.9.9"
        self.rewrite(path, document)
        cases.append((dist, http, sql, f"expected version {self.version}"))

        http, sql, dist = fresh("manifest-duplicate-key")
        path = dist / assets.MANIFEST
        original = path.read_text()
        path.write_text('{"version":"' + self.version + '",' + original[1:])
        cases.append((dist, http, sql, "duplicate JSON key"))

        http, sql, dist = fresh("package-metadata-version")
        path = http / model_fixture.MANIFEST
        document = json.loads(path.read_text())
        document["version"] = "9.9.9"
        self.rewrite(path, document)
        cases.append((dist, http, sql, f"expected version {self.version}"))

        http, sql, dist = fresh("package-metadata-sha")
        path = http / model_fixture.MANIFEST
        document = json.loads(path.read_text())
        document["models"][0]["sha256"] = "0" * 64
        self.rewrite(path, document)
        cases.append((dist, http, sql, "SHA-256 or byte size"))

        http, sql, dist = fresh("package-rehashed")
        name = model_fixture.FEATURES["http"]["models"][-1]
        data = (http / name).read_bytes() + b"\n"
        (http / name).write_bytes(data)
        for metadata in (model_fixture.INVENTORY, model_fixture.MANIFEST):
            path = http / metadata
            document = json.loads(path.read_text())
            if metadata == model_fixture.INVENTORY:
                document["assets"][name] = {
                    "sha256": hashlib.sha256(data).hexdigest(),
                    "size": len(data),
                }
            else:
                for item in document["models"]:
                    if item["asset"] == name:
                        item["sha256"] = hashlib.sha256(data).hexdigest()
                        item["size"] = len(data)
            self.rewrite(path, document)
        cases.append((dist, http, sql, "differs from aggregate mirror bytes"))

        for dist, http, sql, message in cases:
            with self.subTest(dist=dist.name, message=message), self.assertRaisesRegex(
                ValueError, message
            ):
                model_fixture.verify_distribution_models(
                    dist,
                    http,
                    sql,
                    version=self.version,
                    target=TARGET,
                )

    def test_distribution_without_manifest_can_verify_inventory_only(self):
        http, sql = self.fresh_packages("inventory-only-packages")
        distribution = self.stage_distribution("inventory-only")
        (distribution / assets.MANIFEST).unlink()
        result = model_fixture.verify_distribution_models(
            distribution,
            http,
            sql,
            version=self.version,
            target=TARGET,
            require_manifest=False,
        )
        self.assertIsNone(result["manifest"])
        self.assertEqual(
            [entry["asset"] for entry in result["entries"]],
            list(model_fixture.MODEL_ORDER),
        )


if __name__ == "__main__":
    unittest.main()
