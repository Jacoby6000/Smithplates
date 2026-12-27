import hashlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import scale

SERVER = "fastapi/app_factory.py"
CLIENT = "httpx/client_registry.txt"
BINDINGS = "py_bindings/operation_bindings.py"
STRUCTURE = "py_models/structure.py"
ENUM = "py_models/enum.py"
UNION = "py_models/union.py"
SQL = "sql_models/protocol.py.askama"
METHOD = "sql_repo/method.py.askama"
SQLITE = "sql_support/sqlite_transaction.py.askama"
POSTGRES = "sql_support/postgres_transaction.py.askama"


class ScaleTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name).resolve()
        self.baseline = root / "baseline"
        self.candidate = root / "candidate"
        self.baseline.write_bytes(b"old")
        self.candidate.write_bytes(b"new")
        self.sources = root / "templates"
        self.pages = {
            SERVER: b"def make_app(): pass\n",
            CLIENT: b"class Registry: pass\n",
            BINDINGS: b"bindings = {}\n",
            STRUCTURE: b"class Item: pass\n",
            ENUM: b"class Color: pass\n",
            UNION: b"class Choice: pass\n",
            SQL: b"class Repository: pass\n",
            METHOD: b"def find(): pass\n",
            SQLITE: b"def sqlite_transaction(): pass\n",
            POSTGRES: b"def postgres_transaction(): pass\n",
        }
        self.rendered = (SERVER, CLIENT, BINDINGS, STRUCTURE, SQL)
        for name, data in self.pages.items():
            path = self.sources / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        self.addCleanup(self.assert_sources_unchanged)
        model, settings = scale.http(1, 1)
        self.model = root / "model.json"
        self.model.write_bytes(model)
        self.settings = root / "settings.json"
        self.python = json.loads(settings)["python"]
        self.python["sql"] = {
            "outputs": [{"sourceOutputDir": "db", "testOutputDir": "tests"}]
        }
        self.runtime = ("--template-sources", self.sources)

    def assert_sources_unchanged(self):
        files = {
            p.relative_to(self.sources).as_posix(): p.read_bytes()
            for p in self.sources.rglob("*")
            if p.is_file()
        }
        self.assertEqual(files, self.pages)

    def benchmark(self, *args, durations, ignore=None, change=None):
        self.calls = []
        self.settings.write_text(json.dumps({"python": self.python}))

        def generate(command, *, input, capture_output, check):
            self.assertTrue(capture_output)
            self.assertFalse(check)
            self.assertEqual(input, self.model.read_bytes())
            config = json.loads(command[command.index("--settings") + 1].read_bytes())
            out = command[command.index("--output") + 1]
            python = config["python"]
            directory = python.get("templateSourcesDirectory")
            root = Path(directory) if directory else None
            self.calls.append((command[0], root))
            if root:
                self.assertIs(python["enableExternalTemplates"], True)
            else:
                self.assertEqual(config, json.loads(self.settings.read_bytes()))
            self.assert_sources_unchanged()
            for name in self.rendered:
                data = self.pages[name]
                if root and name != ignore:
                    data = (root / name).read_bytes()
                (out / Path(name).stem).write_bytes(data)
            result = subprocess.CompletedProcess(command, 0, b"", b"")
            if change and len(self.calls) == len(durations):
                if change == "bytes":
                    (out / "structure").write_bytes(b"class Item: pass\r\n")
                else:
                    setattr(result, change, b"changed")
            return result

        argv = ["scale.py", str(self.baseline), *map(str, args), "--samples", "2"]
        argv.extend(["--model", str(self.model), "--settings", str(self.settings)])
        ticks = [tick for elapsed in durations for tick in (0, elapsed)]
        with (
            patch.object(sys, "argv", argv),
            patch.object(sys, "stdout", new_callable=io.StringIO) as output,
            patch.object(scale.subprocess, "run", side_effect=generate),
            patch.object(scale.time, "perf_counter_ns", side_effect=ticks),
        ):
            scale.main()
            return json.loads(output.getvalue())

    def test_runtime_probes_copies_then_times_unmodified_sources(self):
        report = self.benchmark(*self.runtime, durations=[99, 90, 80, 4, 2, 6, 6])
        probe = self.calls[0][1]
        self.assertIsNotNone(probe)
        self.assertNotEqual(probe, self.sources)
        bundled = (self.baseline, None)
        runtime = (self.baseline, self.sources)
        self.assertEqual(self.calls[0], (self.baseline, probe))
        self.assertEqual(
            self.calls[1:], [bundled, runtime, runtime, bundled, bundled, runtime]
        )
        self.assertEqual(report["samples_ns"], {"bundled": [2, 6], "runtime": [4, 6]})
        self.assertEqual(report["runtime_over_bundled"], 1.5)
        hashes = {k: hashlib.sha256(v).hexdigest() for k, v in self.pages.items()}
        self.assertEqual(report["template_sha256"], hashes)

    def test_each_requested_target_must_render_its_marker(self):
        for name in self.rendered:
            with self.subTest(name=name):
                with self.assertRaises(ValueError) as error:
                    self.benchmark(*self.runtime, durations=[1], ignore=name)
                self.assertIn(
                    f"Missing runtime template edit: {name}", str(error.exception)
                )

    def test_split_outputs_probe_only_selected_renderers(self):
        del self.python["sql"]
        for targets, rendered in [
            (["server"], (SERVER, BINDINGS)),
            (["client"], (CLIENT, BINDINGS)),
            (["server", "client"], (SERVER, CLIENT, BINDINGS)),
            (["models"], (ENUM,)),
            (["models"], (UNION,)),
        ]:
            with self.subTest(rendered=rendered):
                self.python["http"]["outputs"] = [
                    {"sourceOutputDir": target, "targets": [target]}
                    for target in targets
                ]
                self.rendered = rendered
                self.benchmark(*self.runtime, durations=[1] * 7)
                for name in rendered:
                    with self.assertRaisesRegex(ValueError, name):
                        self.benchmark(*self.runtime, durations=[1], ignore=name)

    def test_default_targets_follow_configured_sides(self):
        del self.python["sql"], self.python["http"]["server"]
        self.rendered = (CLIENT, BINDINGS, STRUCTURE)
        self.benchmark(*self.runtime, durations=[1] * 7)

    def test_mixed_case_features_require_both_sets_of_markers(self):
        self.python = {"HTTP": self.python["http"], "SqL": self.python["sql"]}
        for name in (SERVER, SQL):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, name):
                self.benchmark(*self.runtime, durations=[1], ignore=name)

    def test_null_sides_are_absent_and_empty_objects_are_enabled(self):
        for side, page in (("client", CLIENT), ("server", SERVER)):
            with self.subTest(side=side):
                self.python["http"].update(server=None, client=None)
                self.python["http"][side] = {}
                self.rendered = (page, BINDINGS, STRUCTURE, SQL)
                self.benchmark(*self.runtime, durations=[1] * 7)
                with self.assertRaisesRegex(ValueError, page):
                    self.benchmark(*self.runtime, durations=[1], ignore=page)

    def test_sql_only_probes_protocol(self):
        del self.python["http"]
        self.rendered = (SQL,)
        self.benchmark(*self.runtime, durations=[1] * 7)

    def test_enabled_dialects_require_method_and_transaction_markers(self):
        del self.python["http"]
        for sqlite, postgres, helpers in [
            (True, False, (SQLITE,)),
            (False, True, (POSTGRES,)),
            (True, True, (SQLITE, POSTGRES)),
        ]:
            with self.subTest(helpers=helpers):
                self.python["sql"].update(
                    sqlite={"enable": sqlite}, postgres={"enable": postgres}
                )
                self.rendered = (SQL, METHOD, *helpers)
                self.benchmark(*self.runtime, durations=[1] * 7)
                for name in (METHOD, *helpers):
                    with self.assertRaisesRegex(ValueError, name):
                        self.benchmark(*self.runtime, durations=[1], ignore=name)

    def test_static_only_workload_fails_before_timing(self):
        del self.python["sql"]
        self.python["http"]["outputs"][0]["targets"] = ["runtime"]
        with self.assertRaisesRegex(ValueError, "only static outputs"):
            self.benchmark(*self.runtime, durations=[])
        self.assertEqual(self.calls, [])

    def test_two_binaries_use_the_same_settings_and_report_speedup(self):
        report = self.benchmark(self.candidate, durations=[90, 80, 2, 4, 8, 4])
        a, b = (self.baseline, None), (self.candidate, None)
        self.assertEqual(self.calls, [a, b, b, a, a, b])
        self.assertEqual(
            report["samples_ns"], {"baseline": [4, 8], "candidate": [2, 4]}
        )
        self.assertEqual(report["speedup"], 2)
        self.assertNotIn("template_sha256", report)

    def test_last_sample_must_match_output_and_both_message_streams(self):
        errors = {
            "bytes": "output differs: .*structure",
            "stdout": "stdout/stderr differs",
            "stderr": "stdout/stderr differs",
        }
        for args, count, label in [
            (self.runtime, 7, "runtime"),
            ((self.candidate,), 6, "candidate"),
        ]:
            for change, error in errors.items():
                with (
                    self.subTest(mode=label, change=change),
                    self.assertRaisesRegex(ValueError, f"{label}: {error}"),
                ):
                    self.benchmark(*args, durations=[1] * count, change=change)


if __name__ == "__main__":
    unittest.main()
