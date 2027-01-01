#!/usr/bin/env python3
"""Test standalone provider packages, workflows and offline fixtures."""

import copy
import hashlib
import json
import os
import shlex
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_packages as model_fixture  # noqa: E402
import provider_packages as fixture  # noqa: E402


VERSION = fixture.MODEL_VERSION
CANONICAL = fixture.ROOT / "rust/traits/models"
MISMATCH_VERSION = "9.9.9" if VERSION != "9.9.9" else "9.9.8"
ALL_MODELS = (
    *fixture.FEATURE_MODELS["http"],
    *fixture.FEATURE_MODELS["sql"],
)


def json_bytes(document: dict) -> bytes:
    return (json.dumps(document, indent=2, sort_keys=True) + "\n").encode("utf-8")


def make_workflow(provider: str) -> str:
    spec = fixture.PROVIDERS[provider]
    smoke = spec["smoke"]
    return f"""name: Release
on:
  pull_request:
  workflow_dispatch:
  push:
    tags: ['v[0-9]+.[0-9]+.[0-9]+']
permissions:
  contents: read
jobs:
  build:
    if: github.event_name != 'push' || (github.event.created && github.ref_protected)
    runs-on: ubuntu-24.04
    outputs:
      artifact-id: ${{{{ steps.upload.outputs.artifact-id }}}}
    steps:
      - uses: {fixture.CHECKOUT_ACTION}
      - run: cargo build --locked --release --bin {provider}
      - uses: {fixture.STAGE_ACTION}
        with:
          binary: target/release/{provider}
          dependencies: &dependencies |-
            {spec['dependency_repository']}:{fixture.DEPENDENCY_TAG}
      - name: Smoke
        run: |
          env -i "$PWD/dist/$binary" --settings "$PWD/{smoke['settings']}" --output "$out" < "$PWD/{smoke['model']}"
          grep -Fq {shlex.quote(smoke['grep'])} "$out/{smoke['output']}"
      - id: upload
        uses: {fixture.UPLOAD_ACTION}
  publish:
    needs: build
    if: &release >-
      vars.SMITHPLATES_RELEASES_ENABLED == 'true' &&
      github.event_name == 'push' && github.ref_type == 'tag' && github.ref_protected &&
      github.event.created && !github.event.deleted && !github.event.forced && github.run_attempt == '1' &&
      github.server_url == 'https://github.com' && github.repository == '{spec['repository']}' &&
      github.repository_id == '{spec['repository_id']}' && github.repository_owner_id == '{fixture.OWNER_ID}' &&
      github.event.repository.visibility == 'public' && !github.event.repository.fork
    runs-on: ubuntu-24.04
    environment: plugin-release
    steps:
      - uses: {fixture.PUBLISH_ACTION}
        with:
          repository: {spec['repository']}
          repository-id: '{spec['repository_id']}'
          owner-id: '{fixture.OWNER_ID}'
          plugin: {provider}
          dependencies: *dependencies
  request:
    needs: publish
    if: *release
    runs-on: ubuntu-24.04
    environment: registry-request
    steps:
      - uses: {fixture.REQUEST_ACTION}
        with:
          repository: {spec['repository']}
          repository-id: '{spec['repository_id']}'
          owner-id: '{fixture.OWNER_ID}'
"""


def provider_script(provider: str, *, marker: Path | None = None) -> str:
    spec = fixture.PROVIDERS[provider]
    expected = spec["fixture_output"]
    parent = Path(expected).parent.as_posix()
    lines = [
        "#!/bin/sh",
        "out=",
        'while [ $# -gt 0 ]; do',
        '  if [ "$1" = "--output" ]; then',
        "    shift",
        '    out="$1"',
        "  fi",
        "  shift",
        "done",
    ]
    if marker is not None:
        lines.append(f"/bin/printf '%s\\n' ran > {shlex.quote(str(marker))}")
    lines.extend(
        [
            f'/bin/mkdir -p "$out/{parent}"',
            f"printf '%s\\n' {shlex.quote(spec['fixture_grep'])} > \"$out/{expected}\"",
        ]
    )
    return "\n".join(lines) + "\n"


class ProviderPackageFixtureTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.http = model_fixture.stage_package(
            self.tmp / "http",
            "http",
            version=VERSION,
            canonical_dir=CANONICAL,
        )
        self.sql = model_fixture.stage_package(
            self.tmp / "sql",
            "sql",
            version=VERSION,
            canonical_dir=CANONICAL,
        )
        self.package_manifests = {
            "http": fixture.verify_feature_package(
                self.http, "http", version=VERSION, canonical_dir=CANONICAL
            ),
            "sql": fixture.verify_feature_package(
                self.sql, "sql", version=VERSION, canonical_dir=CANONICAL
            ),
        }

    def make_checkout(self, name: str, *, script: str | None = None) -> Path:
        spec = fixture.PROVIDERS[name]
        checkout = self.tmp / f"checkout-{name}"
        (checkout / ".github/workflows").mkdir(parents=True)
        (checkout / ".github/workflows/release.yml").write_text(
            make_workflow(name), encoding="utf-8"
        )
        (checkout / "Cargo.toml").write_text(
            f'''[package]
name = "{name}"
version = "{VERSION}"
edition = "2024"
license = "MIT"
description = "{spec['repository']} standalone provider"
''',
            encoding="utf-8",
        )
        for key in ("settings", "model"):
            path = checkout / spec["smoke"][key]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("{}\n", encoding="utf-8")
        binary = checkout / "target/release" / name
        binary.parent.mkdir(parents=True)
        binary.write_text(script if script is not None else provider_script(name), encoding="utf-8")
        binary.chmod(0o755)
        return checkout

    def stage_http(self, name: str) -> Path:
        return model_fixture.stage_package(
            self.tmp / name,
            "http",
            version=VERSION,
            canonical_dir=CANONICAL,
        )

    def stage_sql(self, name: str) -> Path:
        return model_fixture.stage_package(
            self.tmp / name,
            "sql",
            version=VERSION,
            canonical_dir=CANONICAL,
        )

    def rewrite(self, path: Path, document: dict) -> None:
        path.write_bytes(json_bytes(document))

    def test_manifest_workflow_and_dependency_graph_for_all_providers(self):
        for name in fixture.PROVIDERS:
            checkout = self.make_checkout(name)
            checked = fixture.verify_provider_checkout(checkout, name)
            self.assertEqual(checked["workflow_dependencies"], fixture.expected_dependencies(name))
            staged = fixture.stage_package_equivalent(
                self.tmp / f"staged-{name}", checkout, name
            )
            manifest, asset = fixture.load_provider_package(
                staged, name, expected_version=VERSION
            )
            self.assertEqual(manifest["dependencies"], fixture.expected_dependencies(name))
            self.assertEqual(manifest["name"], name)
            self.assertEqual(manifest["version"], VERSION)
            self.assertEqual(manifest["plugins"][0]["protocol"], "smithy-run-v1")
            self.assertEqual(
                manifest["plugins"][0]["args"],
                ["--settings", "{settings}", "--output", "{output}"],
            )
            self.assertEqual(asset.name, f"{name}-{fixture.TARGET}")
            self.assertTrue(asset.is_file())
            graph = fixture.verify_dependency_graph(
                name, manifest, self.package_manifests
            )
            self.assertEqual(
                graph["packages"],
                [name, fixture.FEATURE_PACKAGE_NAMES[fixture.PROVIDERS[name]["feature"]]],
            )
            self.assertNotIn("Smithplates/Smithplates", graph["packages"])
            self.assertEqual(
                [entry["repository"] for entry in graph["dependencies"]],
                [fixture.PROVIDERS[name]["dependency_repository"]],
            )

    def test_manifest_rejections(self):
        checkout = self.make_checkout("smithplates-http-rust")
        staged = fixture.stage_package_equivalent(
            self.tmp / "manifest-source", checkout, "smithplates-http-rust"
        )
        original = json.loads((staged / fixture.MANIFEST).read_text())
        asset = staged / f"smithplates-http-rust-{fixture.TARGET}"
        fixture.validate_release_manifest(
            original, "smithplates-http-rust", expected_version=VERSION, binary_path=asset
        )
        mutations = [
            (lambda d: d.pop("dependencies"), "exactly schemaVersion"),
            (lambda d: d.update(extra=True), "exactly schemaVersion"),
            (lambda d: d.update(schemaVersion=2), "unsupported manifest schemaVersion"),
            (lambda d: d.update(name="other"), "manifest name must be"),
            (lambda d: d.update(version=MISMATCH_VERSION), "differs from expected"),
            (lambda d: d.update(version="bad"), "invalid release version"),
            (lambda d: d.update(description=" "), "manifest description"),
            (lambda d: d.update(license=""), "manifest license"),
            (lambda d: d.update(authors=["Someone"]), "unexpected manifest authors"),
            (lambda d: d["dependencies"].pop(), "dependencies must be exactly"),
            (
                lambda d: d["dependencies"].append(
                    {"repository": "Smithplates/smithplates-cli", "tag": "v0.1.0"}
                ),
                "dependencies must be exactly",
            ),
            (
                lambda d: d["dependencies"].__setitem__(
                    0, {"repository": "Smithplates/Smithplates", "tag": "rust-v0.1.0"}
                ),
                "aggregate Smithplates/Smithplates",
            ),
            (
                lambda d: d["dependencies"][0].update(tag=MISMATCH_VERSION),
                "dependencies must be exactly",
            ),
            (lambda d: d.update(plugins=[]), "exactly one plugin"),
            (lambda d: d["plugins"][0].update(name="other"), "plugin name must be"),
            (lambda d: d["plugins"][0].update(protocol="other"), "expected plugin protocol"),
            (lambda d: d["plugins"][0].update(args=["--help"]), "unexpected plugin arguments"),
            (
                lambda d: d["plugins"][0]["targets"].update(
                    {"aarch64-unknown-linux-gnu": d["plugins"][0]["targets"][fixture.TARGET]}
                ),
                "expected only target",
            ),
            (
                lambda d: d["plugins"][0]["targets"][fixture.TARGET].update(asset="other"),
                "target asset must be",
            ),
            (
                lambda d: d["plugins"][0]["targets"][fixture.TARGET].update(sha256="0" * 64),
                "binary SHA-256 differs",
            ),
            (
                lambda d: d["plugins"][0]["targets"][fixture.TARGET].update(sha256="bad"),
                "invalid target SHA-256",
            ),
        ]
        for mutate, message in mutations:
            document = copy.deepcopy(original)
            mutate(document)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                fixture.validate_release_manifest(
                    document,
                    "smithplates-http-rust",
                    expected_version=VERSION,
                    binary_path=asset,
                )

        def fresh(name):
            return fixture.stage_package_equivalent(
                self.tmp / f"manifest-{name}", checkout, "smithplates-http-rust"
            )

        directory = fresh("missing-asset")
        (directory / f"smithplates-http-rust-{fixture.TARGET}").unlink()
        with self.assertRaisesRegex(ValueError, "unexpected or missing files"):
            fixture.load_provider_package(directory, "smithplates-http-rust")

        directory = fresh("extra-file")
        (directory / "extra.txt").write_text("extra")
        with self.assertRaisesRegex(ValueError, "unexpected or missing files"):
            fixture.load_provider_package(directory, "smithplates-http-rust")

        directory = fresh("tampered-asset")
        asset = directory / f"smithplates-http-rust-{fixture.TARGET}"
        data = asset.read_bytes()
        asset.write_bytes(b"!" + data[1:])
        asset.chmod(0o755)
        with self.assertRaisesRegex(ValueError, "binary SHA-256 differs"):
            fixture.load_provider_package(directory, "smithplates-http-rust")

        directory = fresh("duplicate-json")
        path = directory / fixture.MANIFEST
        original_text = path.read_text()
        path.write_text('{"schemaVersion":1,' + original_text[1:])
        with self.assertRaisesRegex(ValueError, "duplicate JSON key"):
            fixture.load_provider_package(directory, "smithplates-http-rust")

    def test_workflow_rejections(self):
        name = "smithplates-http-python"
        spec = fixture.PROVIDERS[name]
        valid = make_workflow(name)
        path = self.tmp / "release.yml"
        path.write_text(valid)
        self.assertEqual(
            fixture.validate_workflow(path, name), fixture.expected_dependencies(name)
        )
        anchor = (
            "          dependencies: &dependencies |-\n"
            f"            {spec['dependency_repository']}:{fixture.DEPENDENCY_TAG}\n"
        )
        mutations = [
            (lambda t: t.replace(anchor, ""), "anchored dependencies block"),
            (
                lambda t: t.replace(
                    f"{spec['dependency_repository']}:{fixture.DEPENDENCY_TAG}",
                    "Smithplates/Smithplates:rust-v0.1.0",
                ),
                "aggregate Smithplates/Smithplates",
            ),
            (
                lambda t: t.replace(
                    anchor,
                    anchor + "            Smithplates/smithplates-sql-core:v0.1.0\n",
                ),
                "workflow dependencies must be exactly",
            ),
            (
                lambda t: t.replace(
                    anchor,
                    anchor + f"            {spec['dependency_repository']}:{fixture.DEPENDENCY_TAG}\n",
                ),
                "duplicate workflow dependency",
            ),
            (
                lambda t: t.replace("          dependencies: *dependencies\n", ""),
                "must reuse the anchored dependencies",
            ),
            (
                lambda t: t.replace(
                    f"github.repository_id == '{spec['repository_id']}'",
                    "github.repository_id == '123'",
                ),
                "missing: github.repository_id",
            ),
            (
                lambda t: t.replace(
                    f"repository-id: '{spec['repository_id']}'",
                    "repository-id: '123'",
                    1,
                ),
                "wrong repository-id",
            ),
            (
                lambda t: t.replace(fixture.STAGE_ACTION, "stage@main"),
                "missing:",
            ),
            (
                lambda t: t.replace(
                    "vars.SMITHPLATES_RELEASES_ENABLED == 'true'", "true"
                ),
                "missing:",
            ),
            (
                lambda t: t.replace("environment: plugin-release", "environment: other"),
                "missing:",
            ),
            (
                lambda t: t.replace("environment: registry-request", "environment: other"),
                "missing:",
            ),
            (
                lambda t: t.replace(spec["smoke"]["settings"], "other.json"),
                "missing smoke fixture token",
            ),
        ]
        for mutate, message in mutations:
            text = mutate(valid)
            self.assertNotEqual(text, valid)
            path.write_text(text)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                fixture.validate_workflow(path, name)
        checkout = self.make_checkout(name)
        (checkout / spec["smoke"]["model"]).unlink()
        with self.assertRaisesRegex(ValueError, "missing smoke fixture file"):
            fixture.validate_workflow(
                checkout / ".github/workflows/release.yml", name, checkout=checkout
            )

    def test_dependency_graph_rejections(self):
        name = "smithplates-sql-python"
        checkout = self.make_checkout(name)
        staged = fixture.stage_package_equivalent(self.tmp / "graph-stage", checkout, name)
        manifest, _ = fixture.load_provider_package(staged, name)
        graph = fixture.verify_dependency_graph(
            name, manifest, self.package_manifests
        )
        self.assertEqual(graph["packages"], [name, "smithplates-sql-models"])

        aggregate = copy.deepcopy(manifest)
        aggregate["dependencies"] = [
            {"repository": "Smithplates/Smithplates", "tag": "rust-v0.1.0"}
        ]
        with self.assertRaisesRegex(ValueError, "aggregate Smithplates/Smithplates"):
            fixture.verify_dependency_graph(name, aggregate, self.package_manifests)

        extra = copy.deepcopy(manifest)
        extra["dependencies"] = [*manifest["dependencies"], fixture.expected_dependencies(name)[0]]
        with self.assertRaisesRegex(ValueError, "dependency graph must contain only"):
            fixture.verify_dependency_graph(name, extra, self.package_manifests)

        with self.assertRaisesRegex(ValueError, "missing verified sql model package"):
            fixture.verify_dependency_graph(name, manifest, {"http": self.package_manifests["http"]})

        wrong_version = copy.deepcopy(self.package_manifests)
        wrong_version["sql"]["version"] = MISMATCH_VERSION
        with self.assertRaisesRegex(ValueError, "model package version"):
            fixture.verify_dependency_graph(name, manifest, wrong_version)

        plugins = copy.deepcopy(self.package_manifests)
        plugins["sql"]["plugins"] = []
        with self.assertRaisesRegex(ValueError, "must contain only models"):
            fixture.verify_dependency_graph(name, manifest, plugins)

        wrong_models = copy.deepcopy(self.package_manifests)
        wrong_models["sql"]["models"].pop()
        with self.assertRaisesRegex(ValueError, "canonical sql models"):
            fixture.verify_dependency_graph(name, manifest, wrong_models)

    def test_rejects_missing_tampered_rehashed_and_version_mismatched_packages_before_execution(self):
        for name in ("smithplates-http-rust", "smithplates-sql-python"):
            feature = fixture.PROVIDERS[name]["feature"]
            marker = self.tmp / f"marker-{name}"
            checkout = self.make_checkout(
                name, script=provider_script(name, marker=marker)
            )
            staged = fixture.stage_package_equivalent(
                self.tmp / f"reject-stage-{name}", checkout, name
            )

            def fresh(label: str):
                if feature == "http":
                    return self.stage_http(f"reject-{name}-{label}-http"), self.stage_sql(
                        f"reject-{name}-{label}-sql"
                    )
                return self.stage_http(f"reject-{name}-{label}-http"), self.stage_sql(
                    f"reject-{name}-{label}-sql"
                )

            def run(http, sql):
                fixture.run_fixtures(
                    http,
                    sql,
                    {name: {"checkout": checkout, "package": staged}},
                    version=VERSION,
                    canonical_dir=CANONICAL,
                )

            cases = []
            http, sql = fresh("missing-package")
            cases.append(((self.tmp / "absent-http", sql), "expected a http package directory"))
            cases.append(((http, self.tmp / "absent-sql"), "expected a sql package directory"))

            http, sql = fresh("missing-asset")
            package = http if feature == "http" else sql
            model = fixture.FEATURE_MODELS[feature][0]
            (package / model).unlink()
            cases.append(((http, sql), "unexpected or missing files"))

            http, sql = fresh("extra-file")
            package = http if feature == "http" else sql
            (package / "extra.smithy").write_bytes(b"extra")
            cases.append(((http, sql), "unexpected or missing files"))

            http, sql = fresh("tampered")
            package = http if feature == "http" else sql
            model = fixture.FEATURE_MODELS[feature][-1]
            data = (package / model).read_bytes()
            (package / model).write_bytes(bytes([data[0] ^ 1]) + data[1:])
            cases.append(((http, sql), "SHA-256 or byte size"))

            http, sql = fresh("rehashed")
            package = http if feature == "http" else sql
            model = fixture.FEATURE_MODELS[feature][-1]
            data = (package / model).read_bytes() + b"\n"
            (package / model).write_bytes(data)
            for metadata in (model_fixture.INVENTORY, model_fixture.MANIFEST):
                path = package / metadata
                document = json.loads(path.read_text())
                if metadata == model_fixture.INVENTORY:
                    document["assets"][model] = {
                        "sha256": hashlib.sha256(data).hexdigest(),
                        "size": len(data),
                    }
                else:
                    for item in document["models"]:
                        if item["asset"] == model:
                            item["sha256"] = hashlib.sha256(data).hexdigest()
                            item["size"] = len(data)
                self.rewrite(path, document)
            cases.append(((http, sql), "canonical model bytes"))

            http, sql = fresh("version")
            package = http if feature == "http" else sql
            for metadata in (model_fixture.INVENTORY, model_fixture.MANIFEST):
                path = package / metadata
                document = json.loads(path.read_text())
                document["version"] = MISMATCH_VERSION
                self.rewrite(path, document)
            cases.append(((http, sql), f"expected version {VERSION}"))

            for (http, sql), message in cases:
                marker.unlink(missing_ok=True)
                with self.subTest(provider=name, message=message), self.assertRaisesRegex(
                    ValueError, message
                ):
                    run(http, sql)
                self.assertFalse(marker.exists(), "provider executed before package validation")

    def test_offline_provider_fixture_projects_and_runs_without_aggregate(self):
        providers = {}
        for name in fixture.PROVIDERS:
            checkout = self.make_checkout(name)
            staged = fixture.stage_package_equivalent(
                self.tmp / f"run-stage-{name}", checkout, name
            )
            providers[name] = {"checkout": checkout, "package": staged}
        projections = self.tmp / "projections"
        result = fixture.run_fixtures(
            self.http,
            self.sql,
            providers,
            version=VERSION,
            canonical_dir=CANONICAL,
            projection_dir=projections,
        )
        self.assertEqual(result["version"], VERSION)
        self.assertIn("smithplates.codegen.http#httpService", json.loads(
            (projections / "http.json").read_text()
        )["shapes"]["example#Inventory"]["traits"])
        self.assertIn("smithplates.codegen.sql#sqlTable", json.loads(
            (projections / "sql.json").read_text()
        )["shapes"]["example#Item"]["traits"])
        for name, state in result["providers"].items():
            self.assertEqual(
                state["graph"]["packages"],
                [
                    name,
                    fixture.FEATURE_PACKAGE_NAMES[fixture.PROVIDERS[name]["feature"]],
                ],
            )
            self.assertIn(fixture.PROVIDERS[name]["fixture_output"], state["files"])
            self.assertNotIn("Smithplates/Smithplates", state["graph"]["packages"])
        verified = fixture.run_fixtures(
            self.http,
            self.sql,
            providers,
            version=VERSION,
            canonical_dir=CANONICAL,
            verify_only=True,
        )
        self.assertNotIn("files", verified["providers"]["smithplates-http-rust"])

    def test_feature_core_staging_scripts_when_available(self):
        base = fixture.ROOT.parent
        http_core = base / "smithplates-http-core"
        sql_core = base / "smithplates-sql-core"
        if not (
            (http_core / "scripts/model_package.py").is_file()
            and (sql_core / "scripts/model_package.py").is_file()
        ):
            self.skipTest("sibling feature-core checkouts are not present")
        http = fixture.stage_feature_package_from_checkout(
            http_core, self.tmp / "core-http"
        )
        sql = fixture.stage_feature_package_from_checkout(
            sql_core, self.tmp / "core-sql"
        )
        fixture.verify_feature_package(
            http, "http", version=VERSION, canonical_dir=CANONICAL
        )
        fixture.verify_feature_package(
            sql, "sql", version=VERSION, canonical_dir=CANONICAL
        )
        name = "smithplates-http-python"
        checkout = self.make_checkout(name)
        staged = fixture.stage_package_equivalent(
            self.tmp / "core-provider-stage", checkout, name
        )
        result = fixture.run_fixtures(
            http,
            sql,
            {name: {"checkout": checkout, "package": staged}},
            version=VERSION,
            canonical_dir=CANONICAL,
        )
        self.assertIn(
            fixture.PROVIDERS[name]["fixture_output"],
            result["providers"][name]["files"],
        )

    def test_sibling_provider_workflows_and_binaries_when_available(self):
        base = fixture.ROOT.parent
        checkouts = {}
        for name in fixture.PROVIDERS:
            checkout = base / name
            if (checkout / ".github/workflows/release.yml").is_file():
                fixture.verify_provider_checkout(checkout, name)
                checkouts[name] = checkout
        if not checkouts:
            self.skipTest("sibling provider checkouts are not present")
        binaries = {
            name: checkout / "target/release" / name
            for name, checkout in checkouts.items()
        }
        if len(checkouts) != len(fixture.PROVIDERS) or not all(
            binary.is_file() for binary in binaries.values()
        ):
            self.skipTest("built sibling provider binaries are not present for all five providers")
        providers = {}
        for name, checkout in checkouts.items():
            staged = fixture.stage_package_equivalent(
                self.tmp / f"sibling-stage-{name}",
                checkout,
                name,
                binary=binaries[name],
            )
            providers[name] = {
                "checkout": checkout,
                "package": staged,
                "binary": binaries[name],
            }
        result = fixture.run_fixtures(
            self.http,
            self.sql,
            providers,
            version=VERSION,
            canonical_dir=CANONICAL,
        )
        for name, state in result["providers"].items():
            self.assertIn(fixture.PROVIDERS[name]["fixture_output"], state["files"])


if __name__ == "__main__":
    unittest.main()
