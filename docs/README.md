# Smithplates documentation

## [Usage](usage/)

Generate from a projected Smithy model:

- [Install](usage/rust-install.md) — unpack the Linux CLI and trait models
- [Getting started](usage/getting-started.md) — SQLite and FastAPI examples
- [Java Smithy](usage/rust-run.md) or [native Rust](usage/rust-embedding.md) — command and library interfaces
- [Support matrix](usage/support.md) — targets, dependencies and limits
- [Configuration](usage/configuration.md) — SQL and HTTP settings reference (canonical)
- [Integration](usage/integration.md) — combined SQL and HTTP walkthrough, OpenAPI coordination, namespace separation
- [SQL plugin](usage/sql-plugin.md) — traits, SQL IR, service IR, and generated artifacts
- [HTTP generation](usage/http-plugin.md) — FastAPI/WebSocket server, Python, TypeScript and Rust clients
- [Custom templates](usage/custom-templates.md) — `outputs.json` decks, `templateDirectory`, additional decks
- [OpenAPI](usage/openapi.md) — projection transforms and OpenAPI Generator coordination
- [Examples](usage/examples.md) — Python and TypeScript petstore references
- [Limitations](usage/limitations.md) — shipped behavior boundaries and roadmap distinctions

## [Contributing](contributing/)

For generator development in this repository:

- [Getting started](contributing/getting-started.md) — build, test and lint
- [Architecture](contributing/architecture.md) — codegen pipeline, modules, packages, and design; reusable fragments in [`reusable-components/`](reusable-components/)
- [Testing](contributing/testing.md) — validation layers and focused commands
- [Template authoring](contributing/template-authoring.md) — bundled rendering, checked templates and golden tests
- [Integration tests](contributing/integration-tests.md) — dialect testcontainers coverage
- [Release](contributing/release.md) — publishing and generated example config workflow
- [Docs maintenance](contributing/docs-maintenance.md) — docs ownership and reusable component sync
- [Roadmap](contributing/roadmap.md) — contributor-facing planning

Module reference: [Rust generator](contributing/rust-generator.md)

Release history: [`CHANGELOG.md`](../CHANGELOG.md)

Conventions: [`AGENTS.md`](../AGENTS.md) and [`.cursor/rules/`](../.cursor/rules/)
