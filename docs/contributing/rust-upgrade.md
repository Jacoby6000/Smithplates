# Rehearse a Python Petstore upgrade and rollback

Use [upgrade.py](../../scripts/rust-upgrade/upgrade.py) to test the
[consumer migration](../usage/rust-migration.md) against the **original**
Petstore application. It changes the generator and one route initializer,
then restores the JVM build. It does not roll back a database.

**Current limit:** [the upgrade fails at `c387b259`](https://github.com/Jacoby6000/Smithplates/issues/179).
The original server seeds a category with a string. The generated SQLite
repository expects `uuid.UUID`, so `test_generated_client` fails on startup.
Of the 107 formatted files, 27 differ, including the initializer. Review
the [SQL UUID and HTTP changes](rust-parity.md#reviewed-output-changes).
Rollback restored all 107 original files and passed 15 tests. The candidate
still needs to pass its own checks.

## Run against a known executable

Use Linux, Python 3.11.4+, Git with
[v0.12.1 at `e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1`](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1),
JDK 17, Coursier (`cs` or `coursier`), `uv` with Python 3.12, Maven Central
and Python package access, and loopback sockets. The script resolves Java
Smithy 1.71.0. It builds neither Scala nor Rust.

From the repository root, isolate setup and reference failures first:

```sh
python3 scripts/rust-upgrade/upgrade.py --scala-only
```

For the full drill, use a trusted prebuilt CLI. This example names the
default debug build:

```sh
SMITHPLATES_BIN=rust/target/debug/smithplates python3 scripts/rust-upgrade/upgrade.py
```

For release evidence, substitute the absolute path to `bin/smithplates`
from the [verified archive](rust-distribution.md#download-and-verify).
Use the matching checkout: `rust/traits/package.py` supplies the trait ZIP,
not the executable's directory. Record the revision, archive digest, printed
CLI SHA-256, terminal output and `rust/target/upgrade/run.*/` path.

## What must pass

Each invocation starts from Git's model, build template, server, application
tests, `pyproject.toml` and `uv.lock`, with **no generated files**. Inspect
`python/build/<name>/build.log` in the printed run directory for each stage.

1. **`reference`:** resolve `com.jacoby6000:smithplates-plugin:0.12.1` into
   an empty Maven cache. If `python/smithy-lock.json` differs from the
   [benchmark digest](rust-benchmark.md#recorded-scala-baseline-2026-12-26),
   stop before comparing generators. Generate FastAPI, HTTPX, SQLite and
   PostgreSQL together with the original namespace and output paths.
2. **`invalid`:** inspect `python/smithy-build-rust.json` and `settings.json`.
   `run::smithplates` replaces the Maven plugin, imports the unpacked
   `models/` and passes unwrapped settings. The script enables external
   templates and sets `python.http.server.additionalTemplatesDirectory` to
   `custom`. Require nonzero exit, `missing_field` in the log and no files
   under `source/smithplates/`. The invalid expression sits in a false branch.
3. **`candidate`:** the script restores [routes.askama](../../scripts/rust-upgrade/custom/routes.askama).
   The [deck](../../scripts/rust-upgrade/custom/outputs.json) overrides
   `python.http.server.apis_init`. [Check the import](../../scripts/rust-upgrade/check_app.py),
   `petstore.api#Petstore` and all ten operation names and Python spellings.
   After locked Ruff `check --fix-only` and `format`, the exact difference
   must be `src/generated/petstore/api/petstore/apis/__init__.py`. SQL
   stays byte-exact.
4. **`rollback`:** after migration setup, the script retries the saved JVM
   build in `finally`, even if the invalid or candidate check fails. It
   compares raw paths and bytes **before** formatting, checks the bundled
   initializer and reruns the application. Require both `Rollback restored`
   and `Migration passed` plus exit zero for a full pass.

Reference, candidate and rollback each use a separate pytest process.
They exercise the generated client, FastAPI startup and SQLite seeding,
REST CRUD, WebSockets and generated SQLite repository tests. Check the
root `tests/conftest.py` and both initial migrations. The comparison covers
PostgreSQL modules and migrations; no PostgreSQL server runs.

## Inspect a difference

From the printed run directory, compare `manifest.json` first. It hashes
formatted generated files **before** the script copies the server and tests
into the tree. The second command shows the file contents after that copy.

```sh
diff -u python/build/reference/manifest.json python/build/candidate/manifest.json
diff -ru python/build/reference/source/smithplates python/build/candidate/source/smithplates
```

Expect `diff` to report the initializer. For other changes, check the
[UUID conversion in the current server](../../example/python/src/server/repository_service.py)
and [reviewed output differences](rust-parity.md). A manifest alone cannot
prove raw rollback equality or a passing pytest run. Keep the failure and
rollback logs together; do not widen the comparison to make a run pass.

## Recorded run, 2026-12-26

OpenJDK 17.0.21.1, Python 3.12.12 and Ruff 0.15.17 ran the debug CLI
(`sha256:9d51a9ff3048119d59377311d6c0902f05365f431f9f94b02f6fdb84801ce0f1`).
Reference, candidate and rollback each generated 107 files and passed 15
tests. Smithy rejected `service.missing_field` without writing files.
Only the formatted routes initializer changed. Rollback restored all 107
raw files. These results describe that debug build, not a release archive.
