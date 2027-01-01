# Check generated output against the Scala baseline

Run the comparison to find changed files. Run the language harnesses to
find broken behavior. Use [Java Smithy](rust-java.md) separately to check
whether the host accepts the source model. A pass in one check cannot
answer the other two questions.

| Scope | Fixtures | Successful trees | Expected path collisions | Tracked output files |
| --- | ---: | ---: | ---: | ---: |
| [Scala v0.12.1, `e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1`](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1) | 55 | 54 | 1 | 1,050 |
| Current checkout | 58 | 57 | 1 | 1,083 |

The current inventory adds `java/sql-entities` (4 files),
`python/sql-migration-engine` (15) and `python/sql-uuid` (14). These have
no Scala reference. The counts describe the inputs, not a completed run.

## Reproduce the comparison

Use a clean checkout with Python 3.9+, Bash 4+, Git, GNU `diff` and
`realpath`, JDK 17, `coursier`, `jq`, `uv` and rustup. From the root:

```bash
scripts/parity/project.sh
(cd rust && cargo build --locked --bin smithplates)
REPORT=$(mktemp -d "$PWD/rust/target/comparison.XXXXXXXX")/report
scripts/parity/compare.sh --report-dir "$REPORT"
(cd rust && cargo test --locked --test embedding -- --ignored)
```

Check each exit status. Expect 58 models and settings, 1,083 tracked golden
files and `0 failed out of 58` for an unfiltered comparison. Save the
printed `Report:` directory, checkout SHA, local changes and CLI identity.
Export `SMITHPLATES_BIN` before comparing and running harnesses to use a
different executable. The embedding test compares Cargo's own CLI with
the library, not that override.

1. **Check inputs.** [project.sh](../../scripts/parity/project.sh)
   [audits the references](#audit-the-references) first. It records
   `revision`, `expected.paths` and `<language>/<fixture>/{model,settings}.json`
   under `rust/target/fixtures/`. Rerun after changing models, traits or
   settings. `revision` alone cannot identify uncommitted edits.
2. **Check settings.** Each fixture supplies `smithy/` and the unwrapped
   `plugins.smithplates` object. For seven consumer decks, compare
   `scala-settings.json` with `settings.json`: the latter enables external
   templates and selects the matching port in `rust/generator/templates/external/`.
   The model and other settings stay the same.
3. **Check output.** [compare.sh](../../scripts/parity/compare.sh)
   generates into the selected report directory. Use a new path with an
   existing parent. Omit `--report-dir` to create a directory under
   `rust/target/rust-parity/run.*/`.
   The [file checker](../../scripts/parity/compare.py) reads the tracked
   paths from Git once and compares the entire `expected/` tree, including migrations,
   root fixtures and shared helpers outside the Scala variant filters.
   Missing, extra, changed or nonregular files fail. To narrow a rerun,
   pass one quoted glob: `scripts/parity/compare.sh 'python/sql-*'`.
   Zero matches is an error.
4. **Check the API boundary.** The [embedding test](../../rust/generator/tests/embedding.rs)
   compares unformatted library artifacts with stdin CLI output. It also
   compares bundled and runtime pages for non-Java fixtures. If only this
   test fails, check the raw output and the projection directories for
   stale inputs before investigating formatters.

### Why a successful replay can fail assembly

[Project.java](../../scripts/parity/Project.java) uses Smithy Model
1.71.0, all five `rust/traits/models/` imports (SQL, SQL service, HTTP,
client bindings and model policies), no transforms and no prelude expansion.
It disables validation **only for test replay**, matching the
[Scala runner](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/scala/com/jacoby6000/smithplates/plugin/codegentest/SmithyBuildTemplateRunner.scala).
That lets primitive SQL results, WebSocket union bindings, two HTTP 302
cases and two invalid trait targets reach generation.

Stock Smithy accepted 30 of the original 55. To reproduce a `Target` error,
run this with Smithy CLI 1.71.0 and expect a nonzero exit:

```bash
smithy ast --no-config rust/traits/models/*.smithy \
  templates/python/tests/sql-boolean-column/smithy
```

Run `scripts/java/smoke.py` for the current validated matrix and
`scripts/java/smoke.py --variants` for the 25
[validated counterparts and API changes](rust-java.md#validated-variants).
Variants never replace pinned inputs or count toward the 58.

### Find the first difference

Open `<report>/<language>/<fixture>/`. Start with `diff`, then follow the
first failing check:

| Symptom | Evidence |
| --- | --- |
| Missing inputs or no `status` | Check the projection and fixture name. A failure before any case starts can come from staging `reviewed/`. |
| Nonzero `status` | Inspect `stderr` and `stdout`. Only `python/http-additional-templates-path-collision` should fail: two entries resolve to `app_factory.py`. Require `Duplicate resolved output path` on stderr and no files, not just any error. |
| Missing or extra files | Compare `expected.paths` with `actual.paths`. Inspect the output deck and track new expected paths only after review. |
| Formatter failure | Read `format.log`. Python uses locked Ruff 0.15.16; Rust uses `rustfmt` from the [client harness toolchain](../../language-test-harnesses/rust/rust-toolchain.toml). |
| Changed contents | Compare `output/` with `expected/` and the [reviewed changes](#reviewed-output-changes) below. Inspect `changes` for SQL union cases. |

The comparator formats `output/` in place. To see raw imports before Ruff
removes unused ones, replay a single case from the root:

```bash
case_dir=rust/target/fixtures/python/sql-enums
out=$(mktemp -d rust/target/one.XXXXXXXX)
SMITHY_ROOT_DIR="$PWD" "${SMITHPLATES_BIN:-rust/target/debug/smithplates}" \
  --settings "$case_dir/settings.json" --output "$out" < "$case_dir/model.json"
```

To reproduce normalization, set `out` to the **absolute** output path:

- In `language-test-harnesses/python`, run
  `uv run --locked ruff check --fix --config pyproject.toml "$out"` then
  `uv run --locked ruff format --config pyproject.toml "$out"`.
- In `language-test-harnesses/rust`, run `rustfmt --edition 2024` on every
  generated `.rs` file.
- Compare Java, TypeScript, SQL and other unformatted files byte for byte.
  Do not normalize line endings, whitespace or paths.

## Execute the Rust generator's output

Run only trusted output: the tests execute generated code and can start
containers. Add Node.js, npm, Docker with access to `postgres:16-alpine`
and the Rust harness toolchain with Clippy to the projection tools above.
Set `REPORT` to the full comparison's printed directory.

```bash
scripts/parity/run-harnesses.sh "$REPORT"
```

For a focused run, append complete suite names, for example
`scripts/parity/run-harnesses.sh "$REPORT" java python typescript rust`
or `scripts/parity/run-harnesses.sh "$REPORT" python-otel`. List each suite
once. The default is two concurrent suites. On a memory-constrained host
or a busy Docker daemon, run in the requested order with:

```bash
SMITHPLATES_HARNESS_JOBS=1 scripts/parity/run-harnesses.sh "$REPORT"
```

`SMITHPLATES_HARNESS_JOBS` accepts `1` or `2` and applies to fresh suites
launched by `./validate`, including the Docker backend. Each suite finishes
lint before running tests. A lint failure still runs the tests. A staging
failure skips that suite. The runner reports all failures and exits nonzero.
`SIGINT` or `SIGTERM` cancels pending suites and signals active process
groups. Processes still in those groups after two seconds receive `SIGKILL`.

[run-harnesses.sh](../../scripts/parity/run-harnesses.sh) copies tracked
test code and inputs into one `rust/target/rust-parity/harness.<suite>.*/`
per suite. Keep `Report:` and each `Harness:` path. Temporary directories,
builds, virtual environments and logs are separate. Rust sets both
`CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` to its private target directory.
Telemetry has its own copy of the Python project for mypy. For fixture suites,
only the report's `<language>/<fixture>/output/` supplies the staged `expected/`
tree.

| Suite | What runs and where to look |
| --- | --- |
| `java` | `javac --release 17 -Xlint:all -Werror` with Jakarta Persistence 3.2.0, then assertions in [Check.java](../../language-test-harnesses/java/Check.java). This tests JPA entities, not Java Smithy assembly. |
| `python` | Ruff, mypy and pytest for HTTP, SQLite and PostgreSQL. The runner clears filters and `SMITHPLATES_TEST_POSTGRES_DSN` for disposable containers. It adds SQL `fresh/test_*.py` for new APIs, including warning-as-error union serialization tests. |
| `typescript` | The [shared setup script](../../scripts/lib/typescript.sh) installs dependencies from the staged [package.json](../../example/typescript/package.json). `tsc` and `tsx` cover all four fixtures, including the default fetch receiver, injected transports, auth, Axios and simulated WebSocket frames. |
| `rust` | One isolated crate checks the staged module with rustfmt, Clippy and `cargo check --locked`, then runs the loopback suite once with `cargo test --locked`. |
| `python-otel` | No comparator fixture. [build-telemetry.sh](../../scripts/parity/build-telemetry.sh) projects `example/python-otel/model` with Smithy CLI 1.71.0 and all five IDLs. It runs the selected CLI per variant, checks helpers against bundled bytes, then runs API-only and SDK tests. Default CLI: `rust/target/debug/smithplates`. |

Rust replay requires the `passed` file written after a successful comparison.
For older or interrupted reports, rerun `./validate --target rust`.
If staging fails, check for unsafe files, incomplete Rust modules and
missing derived SQL tests in `logs/<language>-stage.log`. Otherwise inspect
`logs/<language>-run-tests.log` and, for Python, TypeScript and Rust,
`logs/<language>-run-linters.log`. Require both comparator and harness exit
zero. The harness skips the collision case and does not check byte parity.
SIGINT and SIGTERM stop active preparation, lint and test processes and skip
pending suites. The runner exits with status 130 or 143, respectively.

### Choosing the suite limit

One local Linux replay of the serial runner at `22d9dd90` and one with
two workers used the same 58-case report. Both used four logical CPUs,
two Cargo jobs, fresh client targets, no incremental compilation or Rust
debug info, cached dependencies and a local `postgres:16-alpine` image.

| Runner | Elapsed | User + system CPU | Peak summed RSS | Peak PostgreSQL containers |
| --- | ---: | ---: | ---: | ---: |
| Serial | 811.5 s | 378.1 s | 640 MiB | 2 |
| Two suites | 403.5 s | 369.4 s | 751 MiB | 3 |

The host was shared. These samples include staging. CPU and RSS cover
the runner and its children, excluding Docker services. RSS sampled every
100 ms can count shared pages twice. The extra memory and overlapping
container lifetimes are reasons to keep the limit at two.

The staged paths and bytes matched across all 1,083 fixture files and the
four telemetry builds. Both runs passed Java assertions, 12 TypeScript and
22 Rust tests, 184 HTTP, 56 SQLite and 57 PostgreSQL tests, and telemetry's
API-only check plus 197 default, 39 HTTPX2, 15 metrics and 15 traces tests.
`bash scripts/tests/preparation.sh` checks the scheduler, isolation and
failure paths with stub tools.

## Rebuild and run the independent OpenAPI client

Use a clean, disposable checkout and the [example tools](../../CONTRIBUTING.md#tools-by-target).
The build **replaces generated files**. Java Smithy and `smithplates --openapi`
prepare the specification; OpenAPI Generator 7.12.0 builds an independent
asyncio client. Audit before and after regeneration, check the example diff,
then run the ten shared cases against the new FastAPI server:

```bash
python3 scripts/parity/audit-baseline.py
scripts/run-example-build.sh all
python3 scripts/parity/audit-baseline.py
git diff --exit-code -- example
example/tests/run-tests.sh openapi-reference-python python
```

[CI](../../.github/workflows/rust-generator.yml) selects the packaged CLI,
runs `(cd rust && cargo xtask examples check all)`, then
`example/tests/run-tests.sh typescript python`. The [Python harness](../../example/scripts/python/run-tests.sh)
already exercises both Python clients. Compare fresh exports with
`openapi/openapi.json`, not the pin's obsolete `out/` export, which lacks
`/pets/events`. At the pin, inspect that difference with
`diff -u example/openapi-reference-python/{out/openapi/openapi/Petstore.openapi.json,openapi/openapi.json}`.

## Audit the references

Run `python3 scripts/parity/audit-baseline.py` from the root with
Python and Git. The default check works in shallow clones. The
[manifest](../../scripts/parity/v0.12.1.sha256) records a SHA-256 per
fixture or reference directory. Each hash covers sorted repository paths,
each followed by NUL and the binary SHA-256 of the file contents.

The audit reads tracked paths and working-tree bytes. It rejects missing,
renamed or edited files, symlinks and non-ignored untracked additions within:

- the original 55 sets of `smithy/`, `smithy-build.json` and `expected/`
  where present, including the collision with no output;
- the five relocated IDLs under `rust/traits/models/`. It hashes the
  `sqlManualMigration` suffix separately and checks the original 4,267 SQL
  bytes against the pin;
- five Petstore Smithy sources, `openapi/openapi.json`, all 145 files under
  `src/generated/client/` including generator metadata and the ten shared
  [HTTP cases](../../example/tests/cases/).

To reconstruct the manifest, use Git objects from the pin. Never refresh
it from generated Rust output. Both comparisons below should be silent:

```bash
python3 scripts/parity/audit-baseline.py --from-pin |
  diff -u scripts/parity/v0.12.1.sha256 -
pin=e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1
helper=templates/python/tests/http-fastapi-routing-api/expected/src/generated/smithplates/codegen/http/request_validation.py
git show "$pin:templates/python/src/http/server/request_validation.py" | cmp - "$helper"
```

The second command checks a reference correction. The published plugin
reproduced 21 of 22 `python/http-fastapi-routing-api` files after Ruff.
For stale `request_validation.py`, the audit uses the plugin's verbatim
resource at the same commit, SHA-256
`8a0e4c7a6b53eb8c8f883671cd9baf16f4b3597753e003267a949af2296bd86a`.

For a negative test **only in a disposable checkout**, remove a fixture
and a case from both the index and disk. Expect nonzero exit naming both
affected groups. Discard the checkout afterward.

```bash
git rm -qr templates/python/tests/http-additional-templates-path-collision \
  example/tests/cases/health-check.case.json
python3 scripts/parity/audit-baseline.py
```

## Reviewed output changes

Keep original digests intact. Identify which exact comparison failed before
proposing any reference change.

- **Fetch receiver:** four TypeScript clients bind `fetchFn` to `globalThis`
  for Firefox. The audit checks [original Scala files](../../scripts/parity/v0.12.1/)
  at matching relative paths and permits exactly one constructor assignment
  change per current golden. The comparator uses the current files.
- **Python SQL UUIDs:** UUID columns, generated keys and their foreign keys
  now use `uuid.UUID` instead of strings. The [124 digest pairs](../../scripts/parity/python-sql-uuid.sha256)
  pin the original and current files at each listed path. The audit checks
  current bytes before substituting the original digest. The comparator and
  harness use current trees, including `sql-uuid`. [UUID tests](../../rust/generator/tests/sql_uuid.rs)
  check dataclass bindings against both protocol renderers and inspection,
  parent-row reuse across unique foreign keys and PostgreSQL epoch imports:
  a conflicting `round` alias fails unless confined to a nested JSON model.
- **Decoded SQL unions:** four fixtures require the exact [validator additions](../../scripts/parity/sql-unions/)
  on top of audited UUID goldens. Compare the case's `changes` file with
  its `.diff`. Review the generated model and every path and zero-context
  hunk. Missing validators, unrelated edits and changes to either repository
  fail. Do not replace the Scala files.

### Python HTTP typing changes

The comparator and ordinary [Java matrix](rust-java.md) run
[strict-httpx.py](../../scripts/parity/strict-httpx.py) before generation.
Look under `reviewed/` for **34 revised files** and **49 digest references**.
The script checks counts and original inputs, not just the final text.

- 25 `model_validation.py` files accept a model class or `UnionType`.
  `BaseModel` subclasses call `model_validate`. Other classes and unions
  use a typed `TypeAdapter` constructor: mypy 2.1 rejects `UnionType` for
  Pydantic 2.14's `TypeForm` parameter and gates direct `TypeForm` use
  behind an experimental flag.
- Nine `operation_bindings.py` client files explicitly export
  `ClientOperationHttpBinding` as an alias of the shared class.
- One [digest pair](../../scripts/parity/python-httpx.sha256) covers
  24 copies of `smithplates/codegen/http/bindings.py`. Reverse lookup for
  instances prefers the qualified `__empty__` model key.
- Nine `client_response.py` files bind typed validators per operation.
  Sixteen route modules use those bindings, leave streaming successes to
  the transport and scope repeated query values to comprehensions.
  Check original and revised formatted bytes before changing any digest.

Both comparisons still require every tracked path and exact formatted
bytes. The [standalone test](rust-generator.md) checks inferred types and
other responses. To isolate the shared validator, run from `rust/` with `uv`:

```sh
cargo test --locked --test cli -- --ignored --exact python_model_validation_across_locks
```

This generates one telemetry-disabled HTTPX package. The standard harness's
strict mypy uses `--python-executable` and separate caches for `python` and
`python-otel`. Both interpreters run [the same checks](../../rust/generator/tests/check_validation.py)
for a structure, both union branches and an invalid payload.

## Coverage at the pin

These are historical inputs and checks. Paths below start at `expected/`;
`src` abbreviates `src/generated` for Python and TypeScript. Consumer decks
already count toward the Python totals.

| Target | Reference output | Execution at v0.12.1 |
| --- | --- | --- |
| [Python SQL](../../templates/python/tests/) | 25 cases, 315 files. Both dialects, `db/migrations/{sqlite,postgres}/v1_initial_schema.sql`, `src/example/{models,sqlite,postgres}/`, protocols, enums, `test/conftest.py`, `test/example/<dialect>/` and Postgres stubs. | 12 derived suites per dialect, two case-level collection tests, CRUD, commit and rollback. In-memory SQLite and Testcontainers PostgreSQL. |
| [Python HTTP](../../templates/python/tests/) | 25 cases, 653 files. FastAPI, HTTPX (default async, sync, both), HTTPX2 (both), combined targets, auth, errors, payloads and WebSockets. `src/example/<service>/{apis,client}/`, apps, bindings, namespace models and `src/smithplates/codegen/http/`. | Nine `test_*.py` suites plus `mypy-files.txt` selections. |
| [TypeScript](../../templates/typescript/tests/) | Three `http-fetch-*` and `http-axios-combined-api`, 77 files. `src/example/` models, exports, `<service>/{client,clients}/`, WebSockets and `httpProblem.ts`. | Only `http-fetch-auth-client-api` ran `tsc --noEmit` and `tsx --test`; the rest checked rendering. |
| [Rust reqwest](../../templates/rust/tests/) | `http-json-client-api`: `src/generated/example/{mod,models,client,runtime,http_problem}.rs`. Async, one service, flat JSON models; see [limits](../usage/rust-http-client.md). | `./validate --target rust` linted and ran locked loopback tests including fresh Scala output under `out/source/smithplates/`, not a comparator report. |

Six Python `{http,sql}-additional-templates-{append,override,external}`
cases covered [classpath decks](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/)
and fixture-local files. Inspect `src/example/{custom_once,middleware,ping_output,bookmark_repository_protocol}.py`
as applicable. The seventh deck caused the deliberate collision.

Outside those totals:

- [Telemetry](../../example/python-otel/) used `model/{api,db}.smithy` and
  `smithy-build.json.template` for SQLite, Postgres, FastAPI and both HTTPX
  modes. Inspect `src/generated/smithplates/codegen/_otel*.py`, migrations
  and `tests/` below `language-test-harnesses/python-otel/target*/build/smithy/source/smithplates/`.
  Compare omitted, disabled and empty signals byte for byte and enabled
  helpers against `templates/python/src/http/telemetry/` and
  `templates/python/src/db/telemetry/` before formatting.
- [Petstore](../../example/petstore-smithy-spec/) used `petstore/{api,db}`
  with `example/{python,typescript}/smithy-build.json.template`. Check
  `src/generated`, Python `db/migrations`, `tests/conftest.py` and
  `tests/petstore`. Python and fetch clients exercised FastAPI.
- The [OpenAPI reference](../../example/openapi-reference-python/) used only
  API inputs. For `petstore.api#Petstore`, the build template applied
  `applyHttpProblemHttpError`, `applyHttpServiceRestJson1` and
  `stripSmithplatesHttpCodegenTraits` in order. OpenAPI Generator 7.12.0
  read `openapi/openapi.json` to produce `src/generated/client/petstore_client/`.

## Scala and runtime commands

Run these only in a clean checkout of **v0.12.1**. The current checkout has
no Scala build. Example builds replace generated files; PostgreSQL and
dialect integration need Docker. The language scripts otherwise exercise
checked-in files unless noted above.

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
./scripts/run-example-linters.sh all
SMITHYSTACHE_EXAMPLE_BUILD_DONE=1 ./scripts/run-example-tests.sh all
./example/tests/run-tests.sh typescript python
```

### Diagnostic and divergence checks

- `ConsumerCodegenBuildSpec` checked the path collision above. To inspect
  [Scala's immediate writes](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/main/scala/com/jacoby6000/smithplates/plugin/SmithplatesBuildPlugin.scala#L48-L70),
  run `sbtn 'smithplatesPlugin/testOnly *OpenTelemetrySpec'`. Two `shared`
  writes to `smithplates/codegen/_otel.py` then `other` raised
  `smithplates plugin path collision` but left `shared` on disk. Migration
  writes bypassed that tracker. Rust coalesces identical cross-pass writes
  and validates conflicts before publishing.
- SQLite rejects the old bare epoch expression. Require
  `DEFAULT (unixepoch('subsec'))` in Rust DDL.
- `SmithplatesHttpSettingsSpec` rejected unknown keys, `unsupported HTTP client mode 'blocking'`,
  unknown deck variants and `reqwest.sync`. `RustHttpClientSpec` checked
  `exactly one service`, `recursive`, `unsupported` and `duplicate Rust member`.
  The two Rust build specs required `conflicts with the shared problem` or
  `response payload wrappers are unsupported` and an empty manifest.
  `OpenTelemetrySpec` checked full invalid setting paths and no orphan
  helpers for unmatched filters.
- Reject duplicate IDs, unknown overrides and missing templates. Keep
  `enableExternalTemplates` explicit: external SSP could execute arbitrary
  Scala and must be ported. [Consumer static copy](../usage/support.md#custom-templates-and-files)
  extends Scala's behavior. Preserve bundled verbatim resources and
  `sql-enums` files even though Scala emitted enums outside the deck.

## Recorded run at `e0093bbb`

The original input diff was clean. All 55 models and settings projected;
the 30 models accepted by the CLI matched the assembler's JSON. Replaying
reference files caught injected missing, extra or altered files, invalid
Python, wrong diagnostics, unexpected success and partial output.

The locked reference trees passed 184 HTTP and 38 SQLite tests on CPython
3.14.7 and 22 Rust loopback tests. To repeat that subset at the pin without
Scala regeneration:

```bash
SMITHYSTACHE_PYTHON_IMPL=sqlite ./language-test-harnesses/python/run-tests.sh
(cd language-test-harnesses/rust && cargo test --locked)
```

`http-fastapi-httpx-combined-api` and `http-nested-properties-api` produced
16 Pydantic `UnsupportedFieldAttributeWarning` messages about ineffective
aliases. Check wire behavior, not warning counts.

The later isolated replay used reference output and existing matching
telemetry output. It skipped Scala regeneration, JVM dialect integration
and example regeneration:

| Harness | Recorded passes |
| --- | --- |
| Python | Ruff and mypy on 33 case/target pairs; 184 HTTP, 38 SQLite and 38 PostgreSQL tests |
| TypeScript | Type checking and four fetch auth tests |
| Rust | Formatting, Clippy and 22 loopback tests in each compilation path |
| Telemetry | API-only, 185 default, 39 HTTPX2, 15 metrics-only and 15 traces-only tests |

## Rust cutover results

At cutover the [installed CLI](rust-distribution.md) passed 55 cases
offline without a JDK, Rust tools or checkout: 1,050 files and one expected
collision. Library and stdin bytes matched before formatting on every
success. [Java Smithy](rust-java.md) accepted 29 successful builds, reached
the collision and rejected 25 inputs during assembly.

Fresh Python, TypeScript, Rust and telemetry harnesses passed. The
[Petstore comparison](rust-benchmark.md) matched 107 combined Python files
after Ruff. The pinned example had lacked four HTTP helpers and used inline
bindings. Regeneration reordered the TypeScript operation table without
changing its 20 keyed entries. For current evidence, rerun the checks
above and the [upgrade and rollback drill](rust-upgrade.md).
