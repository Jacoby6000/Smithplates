# Testing

Use a Rust test to isolate a decision, a golden comparison to check files
and a language harness to check behavior. A matching file tree does not
prove that the generated code compiles or runs.

## Choosing what to run

| Question | First check | Then verify |
| --- | --- | --- |
| Did the generator accept or reject the right input? | [Unit or API test](#unit-tests) | `./validate --target generator` |
| Does the host pass the expected projection? | [Trait assembly](rust-traits.md#reproduce-the-clean-builds) | [Java interoperability](rust-java.md) |
| Did a file, import or path change? | [One golden case](#golden-render-tests) | [Run generated code](integration-tests.md) |
| Do the mirrors match the linked crates? | [Compare mirrored bytes](template-authoring.md#template-precompilation) | [Check the full inventory](rust-distribution.md#update-provider-pins) |
| Do compiled and editable pages agree? | [Embedding tests](../../rust/generator/tests/embedding.rs) | [All projected inputs](rust-generator.md#host-checks) |
| Does Petstore still work? | [Example tests](#example-tests) | Compare the regenerated tree and [try a request](../../example/README.md) |
| Can readers still follow the guide? | [Links and embeds](docs-maintenance.md#avoid-drift) | [Runnable tutorials](docs-maintenance.md#run-the-tutorials) |

Install the [tools for your target](../../CONTRIBUTING.md#tools-by-target).
Run `./validate` and script paths from the repository root. Use `./validate --help`
to list targets. With no target, it checks the generator, language harnesses
and examples. **Save edits under `example/` before running the full suite.**

Pass `lint` (alias `build`) or `test` before `--target` to run one action.
For example, `./validate lint --target typescript` checks tracked fixtures;
`./validate test --target typescript` compares and exercises fresh output.
The default runs both. [PowerShell](../../validate.ps1) forwards to Bash,
for example `.\validate.ps1 -Target generator`.

Preview without regenerating files with `./validate --dry-run --target python`.
From `rust/`, `cargo xtask validate` accepts the same actions and targets.
Use `cargo xtask doctor --target python` to check the commands on `PATH`.
The default backend uses local tools. Set `SMITHYSTACHE_VALIDATE_BACKEND`
to `nix` or `docker` to run `./validate` in that environment. Only database
and telemetry testing that needs PostgreSQL requests the Docker socket.
`nix run .#run-linters` and `nix run .#run-tests` default to `--target core`,
which checks the generator and fixtures without rebuilding examples.

From `rust/`, `cargo xtask golden 'python/sql-enums'` compares one fixture.
`cargo xtask examples build python` regenerates a project; `cargo xtask examples
check python` also builds the reference client, lints and runs tests. Set
`SMITHPLATES_BIN` to an absolute executable for `examples` or `docs`.
`validate` and `golden` always use the checkout's generator.

## Unit tests

Run one line from `rust/`. These check the aggregate, not the unit tests
of its dependencies. `--test` selects a binary under
[generator/tests](../../rust/generator/tests/).

```bash
cargo test --locked -p smithplates-traits
cargo test --locked -p smithplates --lib settings::
cargo test --locked -p smithplates --test sql_uuid
cargo test --locked -p smithplates --test jpa
cargo test --locked -p smithplates --test split
cargo test --locked -p smithplates --test embedding
cargo test --locked -p smithplates --test protected
cargo test --locked -p smithplates --test cli
```

For provider changes, run `cargo test --workspace --locked` in the
[owning repository](architecture.md#provider-boundaries). Use codegen core
for neutral types and checked expressions, HTTP core for `http_validate`
and `openapi`, SQL core for `ddl` and `sql_ir`, and the language repository
for renderer tests. Then repeat the aggregate tests with the updated pins.

Check that the intended tests actually ran. For a regression, assert the
specific artifact or diagnostic. For a failed CLI run, also check that no
partial files appeared. Keep Java-dependent cases out of the default suite.

To reproduce `./validate --target generator` one step at a time, run from
`rust/`:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Golden render tests

From the root, choose a fixture, a quoted glob or all cases:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh 'typescript/*'
./scripts/run-template-golden-tests.sh
```

The [runner](../../scripts/run-template-golden-tests.sh) builds the checkout's
CLI. [Projection](../../scripts/parity/project.sh) audits the pinned
references and assembles **all** fixtures into `rust/target/fixtures/`.
Only [comparison](../../scripts/parity/compare.sh) applies the glob.
Expect `PASS` for each selected case and `0 failed out of` a nonzero count.

| Failure | Where to look |
| --- | --- |
| Before `Report:` | Check build tools, the [reference audit](rust-parity.md) and every changed model, even outside the glob. |
| No matches | Use `language/case`, not the path to `smithy/`. Quote wildcards. |
| Generation failed | Under the printed `Report:` directory, open `language/case/stderr` and `status`. [Replay the projected inputs](rust-parity.md#find-the-first-difference). |
| Wrong files | Compare `expected.paths` and `actual.paths` in that case. The expected list comes from Git, not a directory scan. |
| Formatting or content changed | Read `format.log`, `diff` and `output/`. The comparator applies Ruff to Python and rustfmt to Rust. Some pinned cases use reviewed differences. |

[Project.java](../../scripts/parity/Project.java) disables Smithy
validation for compatibility fixtures. A passing golden cannot replace a
[validated host build](rust-java.md). For intentional changes, follow the
[fixture update procedure](template-authoring.md#adding-or-updating-a-golden-case).

## Dialect integration tests

Use `./validate --target python/db/sqlite` for a local database check without
Docker. To execute **fresh** generated repositories, use the
[full Python harness](integration-tests.md#run), not the dialect filter.

## Example tests

Save changes under `example/` first. The [builder](../../scripts/run-example-build.sh)
replaces generated trees, even for `lint`. Edit `smithy-build.json.template`
instead of the rendered build file.

- `./validate --target examples/typescript` rebuilds the client, type-checks
  it and runs its tests. To exercise the live Python server too, rebuild both
  projects with `./validate --target examples`, then run
  `(cd example/tests && ./run-tests.sh typescript python)`.
- `./validate --target examples/python` runs sync, API, WebSocket and
  database tests, then shared HTTP scenarios with the Smithplates and
  OpenAPI Generator Python clients. For an export-only diff, use
  [OpenAPI staging](rust-openapi.md) before regenerating the reference.

Inspect `git status --short -- example` and `git diff -- example`. Explain
any new, changed or missing files rather than accepting regeneration by default.

## Checks outside the default suite

For validation script changes, run `bash scripts/tests/validation.sh` for
fixture selection and linter failures. Run `bash scripts/tests/preparation.sh`
for comparison reports, Rust staging and telemetry builds. Both use temporary
fixtures and stub tools.

## Reproduce generator CI

Use a clean x86-64 Linux checkout. For a shallow clone, run
`python3 scripts/lib/reference.py --fetch` at the root first. This fetches
the [three pinned commits](../../scripts/lib/reference.py) for the benchmark
and rollback tests from `origin` and leaves `HEAD` in place.

Install the [target tools](../../CONTRIBUTING.md#tools-by-target), Python 3.11.4+,
Python 3.12 through `uv`, and [Bubblewrap with user namespaces](rust-distribution.md).
Allow Maven and Python package downloads. From `rust/`, run:

```bash
cargo xtask ci
```

This runs all three [Linux jobs](../../.github/workflows/rust-generator.yml)
in order. Use `cargo xtask ci --dry-run` to list them. Each command projects
its own fixtures. Use separate checkouts to run them concurrently.

| Command | Checks |
| --- | --- |
| `cargo xtask ci workspace` | Task runner, generator, embedding example and ignored projection comparison. Script regressions, tests of benchmark eligibility rules and [upgrade and rollback](rust-upgrade.md) with the debug executable, including forced failure. Java CLI, clean trait assembly, [both matrices](rust-java.md) and five guides. Requires the three history pins above. |
| `cargo xtask ci templates` | Compare all fixtures with the checkout CLI and run all five fresh harnesses on that report. |
| `cargo xtask ci distribution` | Verify the manifest, two clean builds, offline consumer and installation. Replay every projection with the extracted CLI. Rebuild Petstore with the verified executable, run all three clients, audit references and reject changed or untracked example files. |

GitHub runs `workspace` and `templates` in parallel. The required `verify`
job checks both results and commit IDs, then runs `distribution` in a new
checkout. It uploads the verified archives and checksums only on success.
Local archives stay under `rust/target/dist/`. To check the command coverage
without running the suites, run `bash scripts/ci/test_jobs.sh` from the root.
See [Cargo caches](cargo-caches.md) for the Rust client cache boundary and
local measurements.

Run [host comparisons](rust-generator.md#host-checks), [tutorials](docs-maintenance.md#run-the-tutorials)
and [offline installation](rust-distribution.md) separately. To reproduce
a packaged CLI failure, use the same executable, inputs and environment
rather than a local debug build.
