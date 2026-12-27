# Smoke-test a Python Petstore migration

Run the [upgrade script](../../scripts/rust-upgrade/upgrade.py) from the
repository root with a trusted prebuilt CLI. It exercises the
[migration guide](../usage/rust-migration.md) through Java Smithy 1.71.0.

```sh
SMITHPLATES_BIN=rust/target/debug/smithplates python3 scripts/rust-upgrade/upgrade.py
```

The path above is the default. To test an unpacked release, set
`SMITHPLATES_BIN` to its `bin/smithplates`. The script packages trait IDLs
from this checkout, so use the matching checkout. No Cargo or Scala build runs.

Requirements: Linux, Git with [v0.12.1](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1),
Python 3.11.4+, JDK 17, Coursier (`cs` or `coursier`), uv with Python 3.12,
Maven Central and Python package access, and loopback sockets. To check the
published plugin and application alone:

```sh
python3 scripts/rust-upgrade/upgrade.py --scala-only
```

## What must pass

Each run stages the pinned model, build template, server, application tests,
`pyproject.toml` and `uv.lock` under `rust/target/upgrade/run.*/`. Git supplies
no generated files. Each build uses a new `python/build/<name>/` destination.

1. **Reference.** Resolve `com.jacoby6000:smithplates-plugin:0.12.1` from
   Maven Central into an empty cache. Check `smithy-lock.json` against the
   [benchmark digest](rust-benchmark.md). Generate FastAPI, HTTPX, SQLite
   and PostgreSQL together with the original output paths and namespace.
2. **Invalid override.** Unpack the trait ZIP from `rust/traits/package.py`.
   Replace the Maven plugin with `run::smithplates`, import `models/` and
   pass the unwrapped settings to the staged executable. Enable external
   templates and set `python.http.server.additionalTemplatesDirectory` to
   `custom`. An unknown field inside a false branch must fail validation
   without publishing files.
3. **Candidate.** Restore the [checked template](../../scripts/rust-upgrade/custom/routes.askama)
   and regenerate. The [deck](../../scripts/rust-upgrade/custom/outputs.json)
   replaces `python.http.server.apis_init`. Import the generated package
   and verify its service ID and ten operation names and Python spellings.
   After the locked Ruff `check --fix-only` and `format`, only
   `src/generated/petstore/api/petstore/apis/__init__.py` may differ from
   the reference. SQL is compared byte-for-byte.
4. **Rollback.** Even on a failed candidate, rerun the saved JVM build in
   `rollback/`. Require identical paths and raw bytes to the reference
   before formatting. Check the bundled initializer and rerun the tests.

The three application runs use separate Python processes. Each imports the
generated client and calls FastAPI with SQLite startup and seeding, exercises
REST CRUD and WebSockets, and runs the generated SQLite repository tests.
PostgreSQL migrations and modules are compared; no PostgreSQL server runs.

Inspect `python/build/<name>/build.log` for Smithy diagnostics and
`manifest.json` for formatted generated-file hashes. The script then adds
the server and tests to `source/smithplates/` for pytest. To review a
difference, run this from the printed run directory:

```sh
diff -ru python/build/reference/source/smithplates python/build/candidate/source/smithplates
```

## Recorded run, 2026-12-26

OpenJDK 17.0.21.1, Python 3.12.12, Ruff 0.15.17 and the debug CLI
(`sha256:9d51a9ff3048119d59377311d6c0902f05365f431f9f94b02f6fdb84801ce0f1`):

- Reference, candidate and rollback each generated 107 files and passed 15 tests.
- Smithy rejected `service.missing_field` in the invalid override.
  The plugin directory contained no files.
- Only the routes initializer changed after formatting. Rollback matched
  all 107 raw reference files.
