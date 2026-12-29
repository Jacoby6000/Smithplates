# Build and test your first change

For a prose-only edit, skip the Rust build and [check the docs](docs-maintenance.md).
To use a packaged generator instead of changing it, follow
[installation](../usage/rust-install.md).

## Prerequisites

Start at the root of a Git checkout with Bash, [rustup](https://rustup.rs/)
and a C linker. Allow downloads for the first toolchain and dependency
install. The workspace builds without Java, Docker or a database.

## Try a small test

This test calls the public generator with an in-memory HTTP model. It checks
that splitting a package across output roots preserves the combined file set.

```bash
(cd rust && cargo test --locked -p smithplates --test split split_roots_reproduce)
```

Look for `1 passed`, not just a successful exit. Cargo treats an unmatched
test filter as success. If the toolchain or components differ from
[rust-toolchain.toml](../../rust/rust-toolchain.toml), check that you ran
Cargo inside `rust/` with rustup on `PATH`.

## Build the CLI and try the library

```bash
(cd rust && cargo build --locked --bin smithplates --target-dir target)
rust/target/debug/smithplates --version
(cd rust && cargo run --locked -p smithplates --example embed)
```

The CLI prints `smithplates` and its version. The [embedding example](../../rust/generator/examples/embed.rs)
prints Python client paths. Its sink keeps the files in memory. To inspect
files on disk, [run the CLI with a projection](../usage/rust-run.md).

## Verify your edit

1. Find the [source and focused check](../../CONTRIBUTING.md#find-the-change).
   For a bug fix, make the test expose the old behavior before changing the implementation.
2. Run `./validate --target generator`. Expect rustfmt, Clippy and the
   workspace tests to pass. Ignored host tests need [extra setup](rust-generator.md#host-checks).
3. If generated output changes, [compare a fixture](testing.md#golden-render-tests)
   and [exercise the result](integration-tests.md). Install only the
   [tools for those targets](../../CONTRIBUTING.md#tools-by-target) while iterating.
4. Follow the [pull request checklist](../../CONTRIBUTING.md#before-opening-a-pull-request).

## Pre-commit hooks

Optional: with `pre-commit` installed, run `pre-commit install` from the
repository root. The [hooks](../../.pre-commit-config.yaml) select workspace
lint, generated Rust lint, fixture comparison and embed checks by changed
path. They do not run the full suite.
