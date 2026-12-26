# Rust generator compatibility baseline

The reference is [Scala `e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1`](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1)
at `v0.12.1`. Use that revision for every model, deck, setting, golden and
language harness below. [PR #108](https://github.com/Jacoby6000/Smithplates/pull/108)
proposes JVM stdin support; it is outside this baseline.

## Reproduce the comparison

Run from the repository root with Bash, Git, GNU findutils, JDK 17, Coursier,
jq, uv and rustup. The port checkout provides the scripts and Rust crate. Verify
its reference inputs against the pin before attributing a difference to Rust.
One checked-in routing helper was stale at the pin. Regenerating
`python/http-fastapi-routing-api` with the published `0.12.1` plugin reproduced
21 of its 22 files after Ruff. The remaining `request_validation.py` now
matches the released plugin and its verbatim server resource (SHA-256
`8a0e4c7a6b53eb8c8f883671cd9baf16f4b3597753e003267a949af2296bd86a`).

```bash
pin=e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1
helper=templates/python/tests/http-fastapi-routing-api/expected/src/generated/smithplates/codegen/http/request_validation.py
git show "$pin:templates/python/src/http/server/request_validation.py" | cmp - "$helper"
git ls-tree -r --name-only "$pin" modules | grep '/src/main/resources/META-INF/smithy/.*\.smithy$' |
  while read -r path; do git show "$pin:$path" | cmp - "rust/traits/models/${path##*/}" || exit 1; done
git diff --exit-code "$pin" -- 'templates/*/tests/*/smithy/*' \
  'templates/*/tests/*/smithy-build.json' 'templates/*/tests/*/expected/*' \
  'example/petstore-smithy-spec/*.smithy' ":!$helper"
scripts/rust-parity/project.sh
(cd rust && cargo build --locked --bin smithplates)
scripts/rust-parity/compare.sh
```

For a focused run, pass one quoted glob, e.g. `scripts/rust-parity/compare.sh 'python/sql-*'`.
Set `SMITHPLATES_BIN` to test another build. Rerun `project.sh` after changing
models or settings. It writes the checkout `revision`, the tracked file list
`expected.paths` and `<language>/<fixture>/{model,settings}.json` under
`rust/target/fixtures/`. The settings file contains just `plugins.smithplates`.
For the seven consumer decks `scala-settings.json` retains the original
settings. The Rust run enables external templates and points the additional
directory at the corresponding port under `rust/generator/templates/external/`.
Model inputs, other settings and expected files stay unchanged.
To inspect one unformatted result:

```bash
case_dir=rust/target/fixtures/python/sql-enums
out=$(mktemp -d rust/target/one.XXXXXXXX)
SMITHY_ROOT_DIR="$PWD" rust/target/debug/smithplates \
  --settings "$case_dir/settings.json" --output "$out" < "$case_dir/model.json"
```

The [projector](../../scripts/rust-parity/Project.java) uses Smithy Model
1.71.0, the version at the pin. Each source projection assembles one
`templates/<language>/tests/<fixture>/smithy/` with all five IDLs under
`rust/traits/models/`: SQL, SQL service, HTTP,
HTTP client bindings and HTTP model policies. No projection transforms or
prelude expansion are needed for these fixtures.

**Test-only validation exception.** Stock `smithy ast --no-config` accepts
30 of 55 fixtures. The [Scala runner](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/scala/com/jacoby6000/smithplates/plugin/codegentest/SmithyBuildTemplateRunner.scala)
disables model validation. Match it for all 55 so primitive SQL results,
WebSocket union inputs/outputs, two HTTP 302 responses and two invalid trait
targets reach codegen. To reproduce a stock `Target` failure:

```bash
smithy ast --no-config rust/traits/models/*.smithy \
  templates/python/tests/sql-boolean-column/smithy
```

The [comparator](../../scripts/rust-parity/compare.sh) creates an empty output
directory per case under `rust/target/rust-parity/run.*/`. Inspect `status`,
`stdout`, `stderr`, `format.log`, `expected.paths`, `actual.paths` and `diff`
there. It checks all tracked files under each `expected/` against the complete
generated file set, including migrations, root fixtures and shared helpers
outside Scala's variant filters. Missing, extra and changed files fail. No
matches is an error. A nonzero result for any case fails the run except the
specific negative case below.

* Python: from `language-test-harnesses/python`, run `uv run --locked ruff check --fix --config pyproject.toml "$out"`
  then `uv run --locked ruff format --config pyproject.toml "$out"` with an absolute
  output path (Ruff 0.15.16). A formatter failure fails the case. Inspect raw
  imports separately: Ruff can remove unused imports.
* Rust: from `language-test-harnesses/rust`, run `rustfmt --edition 2024`
  on every generated `.rs` with the pinned 1.93.0 toolchain.
* Compare TypeScript, SQL and other nonformatted files byte for byte. No
  whitespace, line-ending or path substitutions.

## Execute the Rust generator's output

Pass the `Report:` directory printed by `compare.sh` to
[`run-harnesses.sh`](../../scripts/rust-parity/run-harnesses.sh). A full
run needs Node.js and npm, Docker with access to `postgres:16-alpine`,
and the projection and formatting tools above. No Scala build or local
plugin publication is required.

```bash
# Set REPORT to the directory from the comparison.
scripts/rust-parity/run-harnesses.sh "$REPORT"

# Or select complete language suites.
scripts/rust-parity/run-harnesses.sh "$REPORT" python typescript rust
scripts/rust-parity/run-harnesses.sh "$REPORT" python-otel
```

The runner prints its fresh `rust/target/rust-parity/harness.*/` directory.
It copies tracked harness code and test inputs there. Only the report's
`<language>/<fixture>/output/` supplies each staged `expected/` tree.
The original fixtures and report stay untouched. Run only trusted output:
the tests execute generated code and can start containers.

* `python`: Ruff, mypy and pytest on HTTP and both SQL dialects. The runner
  clears validation filters and `SMITHPLATES_TEST_POSTGRES_DSN` so database
  tests use disposable containers.
* `typescript`: npm installs dependencies in the isolated example directory.
  Run `tsc` and `tsx` on all four fixtures: fetch, fetch authentication,
  Axios and WebSockets. The ten tests exercise the generated clients with
  injected transports and simulated WebSocket frames.
* `rust`: rustfmt, Clippy, locked Cargo checks and loopback tests. Both
  the normal and fresh compilation paths use copies of the report's module.
* `python-otel`: telemetry has no comparator fixture. The staged runner uses
  [the Rust build script](../../scripts/rust-parity/build-telemetry.sh) to
  project `example/python-otel/model` with Smithy CLI 1.71.0 and the five
  `rust/traits/models/` IDLs. It invokes `rust/target/debug/smithplates`
  for each variant and checks the emitted helpers against the bundled
  resources before running the API-only and SDK tests. If using a different
  generator, export `SMITHPLATES_BIN` for both comparison and execution.

Inspect `logs/<language>-run-{linters,tests}.log` in the printed harness
directory. Each selected language needs its full set of successful generation
results. Missing inputs, missing derived SQL tests and failed harnesses give
a nonzero exit. The path-collision case and byte differences are checked by
`compare.sh`; check both commands' exit codes. The separate Petstore and
OpenAPI examples are outside these four language suites.

## Coverage at the pin

55 fixtures: 54 successful trees, 1 expected error, **1,050 tracked files**.
For template fixtures, paths are relative to `expected/`; `src` abbreviates
`src/generated` in the Python and TypeScript rows.
Consumer cases are included in the Python totals.

| Target | Inputs and emitted files | Execution checks |
| --- | --- | --- |
| [Python SQL](../../templates/python/tests/) | 25 `sql-*` cases enable both dialects. 315 files: `db/migrations/{sqlite,postgres}/v1_initial_schema.sql`, `src/example/{models,sqlite,postgres}/`, protocols and enums, `test/conftest.py`, `test/example/<dialect>/` tests and Postgres stubs. | 12 derived suites per dialect; SQLite in memory, PostgreSQL via Testcontainers. Include the two case-level collection tests, CRUD, commit and rollback. |
| [Python HTTP](../../templates/python/tests/) | 25 `http-*` cases, 653 files. FastAPI, HTTPX (default async, sync, both), HTTPX2 (both), combined targets, auth, errors, payloads and WebSockets. `src/example/<service>/{apis,client}/`, app and binding modules, namespace models, `src/smithplates/codegen/http/`. | Nine case-level `test_*.py` suites; `mypy-files.txt` selects additional checks. Petstore exercises server and clients together. |
| [TypeScript](../../templates/typescript/tests/) | Three `http-fetch-*`, one `http-axios-combined-api`, 77 files. `src/example/` models and exports, `<service>/{client,clients}/`, WebSocket and shared `httpProblem.ts`. | Only `http-fetch-auth-client-api` has `tsconfig.json` and a `*.test.ts` at this pin. Run `tsc --noEmit` and `tsx --test` via the scripts below. Other fixtures are render checks. |
| [Rust reqwest](../../templates/rust/tests/) | One `http-json-client-api`: `src/generated/example/{mod,models,client,runtime,http_problem}.rs`. Async, one selected service, flat JSON models; see [limits](../usage/rust-http-client.md). | `./validate --target rust` checks lint, locked Cargo loopback tests and fresh Scala output under `out/source/smithplates/`. It does not read the comparator report. |
| Consumer decks | Python `{http,sql}-additional-templates-{append,override,external}`. Check `src/example/{custom_once,middleware,ping_output,bookmark_repository_protocol}.py` as applicable. Classpath decks live in [test resources](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/); filesystem decks live in the fixture. | Six success cases; a seventh deliberately collides. The Rust run selects the ported templates and preserves the output and override semantics. |
| [Python telemetry](../../example/python-otel/) | `model/{api,db}.smithy` and `smithy-build.json.template`. SQLite, Postgres, FastAPI, HTTPX both modes. Helpers in `src/generated/smithplates/codegen/_otel*.py`, migrations and `tests/` under `language-test-harnesses/python-otel/target*/build/smithy/source/smithplates/`. | Separate generated harness: API-only, both signals, HTTPX2, metrics only, traces only. Compare omitted, disabled and empty signals byte for byte; verify enabled helpers against `templates/python/src/telemetry/` before formatting. |
| [Petstore](../../example/petstore-smithy-spec/) | `petstore/{api,db}` with `example/{python,typescript}/smithy-build.json.template`. Check `src/generated`, Python `db/migrations`, `tests/conftest.py` and `tests/petstore`. | Python and fetch clients against FastAPI. |
| [OpenAPI reference](../../example/openapi-reference-python/) | API inputs only. `smithy-build.json.template` applies `applyHttpProblemHttpError`, `applyHttpServiceRestJson1`, `stripSmithplatesHttpCodegenTraits` in order for `petstore.api#Petstore`. `openapi/openapi.json` feeds OpenAPI Generator 7.12.0 → `src/generated/client/petstore_client/`. | Separate asyncio client against FastAPI. No `plugins.smithplates` entry or Rust golden comparison. |

## Scala and runtime commands

Use a clean checkout of the pin for these checks. Example builds replace
generated files. PostgreSQL and dialect integration checks require Docker.
The language scripts exercise checked-in trees unless noted above.

```bash
sbtn 'smithplatesPlugin/testOnly *CodegenTemplateTestSuite *ConsumerCodegenBuildSpec *ConsumerCodegenOutputValidatorSpec *OpenTelemetrySpec *HttpOutputSelectionSpec *SmithplatesHttpSettingsSpec *SmithplatesSqlSettingsSpec *RustProblemCollisionBuildSpec *RustResponsePayloadBuildSpec'
sbtn 'smithplatesHttpServiceRenderer/testOnly *RustHttpClientSpec'
sbtn smithplatesSqlDdlRendererSqliteIt/test
sbtn smithplatesSqlDdlRendererPostgresIt/test
./language-test-harnesses/python/run-linters.sh
./language-test-harnesses/python/run-tests.sh
./language-test-harnesses/typescript/run-linters.sh
./language-test-harnesses/typescript/run-tests.sh
./validate --target rust
./language-test-harnesses/python-otel/run-tests.sh
./scripts/run-example-build.sh all
./validate --target examples/python
./validate --target examples/typescript
cd example/tests
./run-tests.sh python python
./run-tests.sh typescript python
./run-tests.sh openapi-reference-python python
```

## Recorded run at `e0093bbb`

The input diff was clean. Projection produced 55 models and 55 unwrapped
settings objects. All 30 models accepted by the CLI matched the assembler's
JSON. Replaying the checked-in files through the comparator verified
normalization and file checks. Injected missing, extra and altered files,
invalid Python, wrong diagnostics, unexpected success and partial output
all failed the comparison.

The reference trees passed 184 HTTP and 38 SQLite tests with CPython 3.14.7
and the locked Python harness, plus 22 Rust loopback tests. Reproduce that
subset without rebuilding Scala:

```bash
SMITHYSTACHE_PYTHON_IMPL=sqlite ./language-test-harnesses/python/run-tests.sh
cd language-test-harnesses/rust
cargo test --locked
```

`http-fastapi-httpx-combined-api` and `http-nested-properties-api` produced
16 Pydantic `UnsupportedFieldAttributeWarning` messages about ineffective
aliases. Preserve tested wire behavior; the warning count is informational.

The subsequent isolated harness replay used the comparator's reference
output and existing telemetry output generated with matching model and
template inputs. Ruff and mypy passed for 33 case/target combinations.
Pytest passed 184 HTTP, 38 SQLite and 38 PostgreSQL tests. TypeScript
passed type checking and four fetch auth tests. Rust passed formatting,
Clippy and 22 loopback tests in each compilation path. Telemetry passed
the API-only check, then 185 default, 39 HTTPX2, 15 metrics-only and
15 traces-only tests.

These counts describe the reference run. Run both scripts above to check
the Rust generator. The replay omitted Scala regeneration, JVM dialect
integration tests and example regeneration to keep the checkout unchanged.

## Rust cutover results

The [installed CLI](rust-distribution.md) passed all 55 cases in isolated
processes without network access, a JDK, Rust tools or a source checkout.
The comparison covered 1,050 files and the expected path collision.
The library and stdin interface produced identical bytes on every successful
projection before formatting. [Java Smithy](rust-java.md) passed 29 builds,
rejected the collision and rejected 25 models during assembly as expected.

The fresh Python, TypeScript, Rust and telemetry harnesses passed. The
[Petstore comparison](rust-benchmark.md) matched all 107 combined Python
files after Ruff. The older checked-in Petstore example lacked four shared
HTTP helpers and used the previous inline bindings. Regeneration also
reordered the TypeScript operation table; all 20 keyed entries were unchanged.
The [upgrade test](rust-upgrade.md) verifies the consumer override and rollback.

## Diagnostic and divergence checks

* **Preserve:** `python/http-additional-templates-path-collision` appends a
  second `app_factory.py` at the same resolved path. `ConsumerCodegenBuildSpec`
  requires `Duplicate resolved output path`. Require nonzero exit, that
  substring on stderr and no files. An unrelated template error fails.
* **Intentional change:** SQLite epoch defaults use
  `DEFAULT (unixepoch('subsec'))`. SQLite rejects the unparenthesized
  expression produced by the Scala renderer.
* **Intentional change:** [Scala's path tracker](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/main/scala/com/jacoby6000/smithplates/plugin/SmithplatesBuildPlugin.scala#L48-L70)
  writes each artifact immediately. Reproduce with `sbtn 'smithplatesPlugin/testOnly *OpenTelemetrySpec'`:
  the shared tracker test writes `shared` twice at `smithplates/codegen/_otel.py`,
  then `other`. The exception contains `smithplates plugin path collision`;
  the file still contains `shared`. SQL migration writes also bypass the
  tracker. Keep identical cross-pass writes idempotent and reject conflicts,
  but require validation before publishing any files in the port.
* **Preserve validation:** `SmithplatesHttpSettingsSpec` rejects unknown keys,
  `unsupported HTTP client mode 'blocking'`, unknown deck variants and
  `reqwest.sync`. `RustHttpClientSpec` checks `exactly one service`,
  `recursive`, `unsupported` and `duplicate Rust member`. The two Rust build
  specs require `conflicts with the shared problem` or `response payload wrappers are unsupported`
  and an empty manifest. `OpenTelemetrySpec` checks the full invalid setting
  path and no orphan helpers on unmatched service filters.
* **Preserve deck checks:** duplicate IDs, unknown overrides and missing
  templates fail. Filesystem templates require `enableExternalTemplates`;
  Scala warns that external SSP executes arbitrary Scala. Port the templates
  and keep the opt-in boundary. [Consumer static copy](../usage/limitations.md#codegen-extension-residuals)
  is unwired in Scala; any new support is an extension. Preserve bundled
  verbatim resources and SQL enum files (`sql-enums`), even though Scala
  emits enums outside the deck.
* **Stale example:** at `v0.12.1`, `diff -u example/openapi-reference-python/{out/openapi/openapi/Petstore.openapi.json,openapi/openapi.json}`
  shows the old `out/` export lacks `/pets/events`. The Rust build drops
  this stale directory. Compare fresh exports with `openapi/openapi.json`.
