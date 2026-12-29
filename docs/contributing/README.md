# Contributing

Changing output just for your application? [Override a template](../usage/rust-custom-templates.md)
without rebuilding Smithplates. The guides below cover changes to Smithplates itself.

## Start here

1. [Set up a checkout](getting-started.md). Run Cargo from [`rust/`](../../rust/)
   so it picks up the pinned toolchain.
2. [Check the Rust workspace](../../CONTRIBUTING.md) with `./validate --target plugin`
   from the repository root. This check doesn't need a JDK.
3. [Follow the generation pipeline](architecture.md) from a Smithy model
   to the files you want to change.

## Find the code to change

- [Trace the CLI and library](rust-generator.md) through validation, planning and rendering.
- [Load and validate Smithplates traits](rust-traits.md) in Java Smithy and Rust hosts.
- [Trace SQL generation](sql-architecture.md) from tables and operations to schema and query code.
- [Trace HTTP generation](http-architecture.md) from operation bindings to routes and clients.
- [Change a bundled template](template-authoring.md) and update its expected output.
- [Change the Rust client renderer](rust-http-client.md) and test it against a local server.
- [Update the guides and shared diagrams](docs-maintenance.md) when behavior changes.

## Compatibility and testing

- [Choose a test target](testing.md) for the change you're making.
- [Run generated code](integration-tests.md) against databases and HTTP transports.
- [Compare files and diagnostics](rust-parity.md) against the pinned Scala baseline.
- [Check Java Smithy interoperability](rust-java.md) by comparing `run::` and direct CLI output.
- [Verify the Petstore OpenAPI export](rust-openapi.md) from a staged model.
- [Rehearse an upgrade and rollback](rust-upgrade.md) with the Python Petstore.
- [Measure generation time, memory and package size](rust-benchmark.md).

## Maintainer guides

- [Scope a proposal](roadmap.md) against [current target support](../usage/support.md).
- [Review the release checklist](release.md) before tagging.
- [Build and verify the CLI and source archives](rust-distribution.md).

[Project conventions](../../AGENTS.md) · [Changelog](../../CHANGELOG.md)
