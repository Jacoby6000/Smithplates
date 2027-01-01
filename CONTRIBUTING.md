# Contributing to Smithplates

Start at the root of a Git checkout. For prose edits, run
`python3 scripts/docs/check-doc-links.py` with Python 3.9+ and follow the
[docs checks](docs/contributing/docs-maintenance.md). No Rust build needed.

For generator changes, install [rustup](https://rustup.rs/) and a C linker.
Run Cargo inside `rust/` for the [pinned toolchain](rust/rust-toolchain.toml).
This first test needs neither Java nor Docker:

```bash
(cd rust && cargo test --locked -p smithplates --test split split_roots_reproduce)
```

Look for `1 passed`: splitting an HTTP package across directories should
preserve every file. Cargo also exits successfully for **zero** matches.

## Find the change

- Trace a model through the [pipeline](docs/contributing/architecture.md),
  [trait assembly](docs/contributing/rust-traits.md), [Java Smithy host](docs/contributing/rust-java.md)
  and [Rust generator](docs/contributing/rust-generator.md).
- Change [SQL or JPA](docs/contributing/sql-architecture.md), [HTTP bindings](docs/contributing/http-architecture.md),
  the [Rust client](docs/contributing/rust-http-client.md), [OpenAPI export](docs/contributing/rust-openapi.md)
  or a [bundled template](docs/contributing/template-authoring.md).
- [Benchmark the generator](docs/contributing/rust-benchmark.md),
  [verify packages](docs/contributing/rust-distribution.md) or [check a release](docs/contributing/release.md).

## Validate a change

1. Choose a [focused test](docs/contributing/testing.md). For a bug, show it
   failing before the fix and passing afterward.
2. Run `./validate --target generator` for the Rust workspace. The `rust`
   target tests the **generated client** instead.
3. If output changes, [compare a fixture](docs/contributing/testing.md#golden-render-tests)
   and [run the result](docs/contributing/integration-tests.md). Check the
   [compatibility baseline](docs/contributing/rust-parity.md) before editing expected files.

From `rust/`, preview the steps with `cargo xtask plan --target python`
or check required commands with `cargo xtask doctor --target python`.
`doctor` checks executable versions. It does not start Docker or install
packages. The [task runner](rust/xtask/) has its own workspace and lockfile.
Run its tests with `cargo test --locked --manifest-path xtask/Cargo.toml`.

## Propose a change

Check [support and limitations](docs/usage/support.md) and the [changelog](CHANGELOG.md).
In an issue, include a minimal model, settings, affected targets and actual
versus expected output. If callers must change, explain how to
[upgrade and roll back](docs/contributing/rust-upgrade.md).

## Before opening a pull request

- Update the affected guides, examples and changelog for user-visible changes.
- For code changes, save local example edits first. **`./validate` regenerates
  sources and tests under `example/`.** Run it for the full suite, then
  inspect `git status --short` and `git diff --check`.
- Include the before-and-after output or diagnostic, commands and results in
  the pull request. Note any checks you skipped and why.

## Tools by target

Set `SMITHYSTACHE_VALIDATE_BACKEND=nix` or `SMITHYSTACHE_VALIDATE_BACKEND=docker`
to run `./validate` in the development shell. For image changes, run
`bash scripts/tests/docker-image-cache.sh` with Git and Bash, then
`bash scripts/tests/docker-dev-shell.sh` with Nix and Docker to compare tool
versions. The first Docker run builds the image. Linked worktrees use a
temporary read-only copy of the current Git index and HEAD in the container.

Use local tools on `PATH`. For repository scripts use Bash 4+, Git and GNU
utilities including `find`, `tar`, `realpath` and `sha256sum`.
Language validation builds the generator and compares golden files first.
Install the golden comparison tools plus the tools for your language.

| Work | Additional tools |
| --- | --- |
| Generator and local CLI builds | rustup and a C linker as above |
| Golden comparisons, including one fixture | Generator tools, Python 3.9+, GNU `diff`, JDK 17, `coursier` and `jq`. Python comparisons also need `uv`. |
| Python | `uv`, Python 3.12+ for telemetry, Docker for PostgreSQL and telemetry. SQLite needs no Docker. |
| TypeScript | Node.js 22 and npm |
| Generated Rust | rustup with the [client harness toolchain](language-test-harnesses/rust/rust-toolchain.toml) |
| [Petstore examples](example/README.md) | Generator and language tools, Python 3, JDK 17 and Java Smithy CLI 1.71.0 (`SMITHY_BIN`, `smithy` or Coursier). The reference build uses `curl` for OpenAPI Generator. |
| [Runnable tutorials](docs/contributing/docs-maintenance.md#run-the-tutorials) | Generator tools, Java Smithy CLI 1.71.0, Python 3.12+ with SQLite 3.35+ and `uv` |
