# Getting started

## Prerequisites

Install [rustup](https://rustup.rs/) and a C linker. Use Bash and Git for
the repository scripts. The Rust workspace tests use in-memory projections.
For golden fixtures, language harnesses and examples, check the
[tools by target](../../CONTRIBUTING.md#tools-by-target).

## Typical workflow

From the repository root, check the generator first:

```bash
./validate --target generator
```

This runs rustfmt, Clippy and the locked workspace tests. `--target rust`
exercises the [generated reqwest client](rust-http-client.md).

To build the CLI and try the embedding example, run Cargo from `rust/`
so rustup selects the [workspace toolchain](../../rust/rust-toolchain.toml):

```bash
cd rust
cargo build --locked --bin smithplates
cargo run --locked -p smithplates --example embed
```

The debug executable is `rust/target/debug/smithplates` relative to the
repository root. See [Run the Rust generator](../usage/rust-run.md) to try
it with a projection and settings file.

## Tests

Return to the repository root. Choose a [focused check](testing.md) for
the affected output, then run `./validate` for the full suite. Full
validation regenerates examples; review local changes under `example/`
before running it.

## Pre-commit hooks

Optionally run `pre-commit install` at the repository root. The
[hooks](../../.pre-commit-config.yaml) select workspace linting, client
checks, golden comparisons and documentation checks by changed path.

## Maven Central

For the previous plugin, see [v0.12.1 setup and publishing](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/getting-started.md).
For current packages, see [Rust distribution](rust-distribution.md).

### GitHub Actions secrets

The [v0.12.1 signing credentials](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/getting-started.md#github-actions-secrets)
applied to Maven publishing. The Rust archive workflow uses read-only
repository permissions.
