# Rehearse a Python Petstore upgrade and rollback

Use [upgrade.py](../../scripts/rust-upgrade/upgrade.py) to test the
[consumer migration](../usage/rust-migration.md) with Python Petstore.
Only the candidate gets the UUID adapter and custom route initializer.
Rollback rebuilds the original application with the JVM plugin. Each
test uses a disposable database; plan deployed database recovery separately.

## Run against a known executable

Use Linux, Python 3.11.4+, Git with
[v0.12.1 at `e0093bbb`](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1)
and [the UUID adapter at `8fe9ea10`](https://github.com/Jacoby6000/Smithplates/tree/8fe9ea104a312e68d382769d7cb85983da82cd07/example/python/src/server),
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
export SMITHPLATES_BIN=rust/target/debug/smithplates
python3 scripts/rust-upgrade/upgrade.py
python3 scripts/rust-upgrade/test_upgrade.py -v
```

The [regression tests](../../scripts/rust-upgrade/test_upgrade.py) check
missing, extra and altered files, the server migration and partial output
on invalid input. With `SMITHPLATES_BIN` set they also append an unreviewed
comment to a temporary route template. The test passes only if the
candidate fails comparison and rollback succeeds. Without the variable
the failure drill is skipped.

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
   After checking the generated files, the script verifies the candidate
   copies of `repository_service.py` and `database.py` against `e0093bbb`,
   installs those two files from `8fe9ea10` and checks the installed bytes.
   Inspect the application change with
   `git diff e0093bbb 8fe9ea10 -- example/python/src/server`.
4. **`rollback`:** the script retries the saved JVM build in `finally`,
   including on migration setup failure. It compares raw paths and bytes
   **before** formatting, checks the bundled initializer and reruns the
   original server and tests. Require both `Rollback restored` and
   `Migration passed` plus exit zero for a full pass.

Reference, candidate and rollback each use a separate pytest process.
They exercise the generated client, FastAPI startup and SQLite seeding,
REST CRUD, WebSockets and generated SQLite repository tests. Check the
root `tests/conftest.py` and both initial migrations. The comparison covers
PostgreSQL modules and migrations; no PostgreSQL server runs.
The [candidate checks](../../scripts/rust-upgrade/check_uuid.py) also cover
UUIDs in joined records, string IDs on the wire, nullable owners, conversion
of legacy empty owners on restart, 404 for malformed lookup IDs, 422 for
malformed write references and rejection of strings by the SQL repository.

## Reviewed files

After locked Ruff `check --fix-only` and `format`, every generated tree
must match [formatted.sha256](../../scripts/rust-upgrade/formatted.sha256).
Each row gives the reference SHA-256, candidate SHA-256 (`-` means identical)
and relative path. All 107 paths are required. Of the 27 differences:

- **18 SQL files:** three protocols, three model modules, six repositories
  and six generated test modules use UUIDs for keys and references. Models
  also validate decoded `FulfillmentState` unions. Both initial migrations
  and the root test fixture stay identical.
- **Eight HTTP files:** four route clients use typed response bindings.
  The other changes cover response parsing, the operation binding alias,
  model and union validation and qualified `__empty__` lookup. See the
  [typing changes](rust-parity.md#python-http-typing-changes).
- **One initializer:** `src/generated/petstore/api/petstore/apis/__init__.py`
  exports the custom service description and operation map.

## Inspect a difference

From the printed run directory, compare the raw rollback manifests and
the formatted manifests. Both exclude the server and application tests.
The recursive diff also includes those files after the script copies them.

```sh
cmp python/build/reference/raw-manifest.json python/build/rollback/raw-manifest.json
diff -u python/build/reference/manifest.json python/build/candidate/manifest.json
diff -ru python/build/reference/source/smithplates python/build/candidate/source/smithplates
```

Expect `cmp` to be silent. Review both sides of each `diff` before changing
any digest. Keep failure and rollback logs together.

## Recorded run, 2026-12-29

Tested the Linux preview from [CI run 52470082641](https://github.com/Jacoby6000/Smithplates/actions/runs/52470082641)
at [`32193fa1`](https://github.com/Jacoby6000/Smithplates/tree/32193fa13d2686b213171f0e252d55a2f0bafea4)
with the updated rehearsal, OpenJDK 17.0.21.1, Smithy 1.71.0, Python
3.12.12 and Ruff 0.15.17. The executable and five trait models matched
the CI archive. This was a preview build.

- `smithplates-0.1.0-x86_64-unknown-linux-gnu.tar.gz` SHA-256:
  `422a50cc0527051161c65d48170a4bf70be85d1e4efa2341e5bd303adc12019c`
- `bin/smithplates` SHA-256:
  `3f7854872eb67ea182b9f5a2e5f526254297d2ea46c2069d531211909807d9e8`

Reference passed 15 tests, candidate 18 and rollback 15. Pytest reported
7, 12 and 7 warnings respectively, including Pydantic warnings about
ineffective request aliases. All 107 paths matched, with the 27 reviewed
formatted changes. Smithy rejected
`service.missing_field` in the false branch without writing files.
Rollback restored all 107 raw files and passed all 15 tests after success,
after the forced initializer mismatch and in a separate run that raised
an exception in `migrate` during setup.
