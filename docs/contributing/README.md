# Contributing

Guides for **developing** Smithplates itself. The Rust workspace is in
[`rust/`](../../rust/). Building and testing the generator there requires
no JDK. Java Smithy is an optional host for interoperability checks.

## Start here

| Document | Topic |
|----------|-------|
| [Contributing](../../CONTRIBUTING.md) | Toolchain, build, lint and validation commands |
| [Generator architecture](rust-generator.md) | CLI, library, settings, model validation, planner and renderers |
| [Bundled target support](../usage/support.md) | Output families, required libraries and target-specific limits |
| [Trait models](rust-traits.md) | IDL imports, packaging and supplemental validation |
| [Custom templates](../usage/rust-custom-templates.md) | Output decks, bindings and checked expressions |

## Compatibility and testing

| Document | Topic |
|----------|-------|
| [Compatibility baseline](rust-parity.md) | Fixture projection, golden comparisons, diagnostics and generated-code harnesses |
| [Java Smithy](rust-java.md) | Compare `run::` and standalone CLI output with host validation enabled |
| [OpenAPI](rust-openapi.md) | Stage a transformed projection and compare the Petstore export |
| [Upgrade and rollback](rust-upgrade.md) | Regenerate Python SQL and HTTP together, check a template override and run the application tests |
| [Benchmark](rust-benchmark.md) | Measure fresh generation and distribution size against v0.12.1 |

## Maintainer guides

| Document | Topic |
|----------|-------|
| [Distribution](rust-distribution.md) | Build, verify and publish the CLI and source archives |
| [Offline verification](../usage/rust-install.md#build-and-verify-distributions) | Rebuild the source archive and compare the packaged CLI with a separate Rust application |

Before publishing, check every [bundled target](../usage/support.md), review
[reference diffs](rust-parity.md) and [benchmark results](rust-benchmark.md),
and exercise the [migration and rollback](../usage/rust-migration.md).
Unresolved compatibility failures block release.

[Conventions](../../AGENTS.md) · [Changelog](../../CHANGELOG.md) ·
[Scala contributor docs at v0.12.1](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/contributing)
