# Architecture

Smithplates is a Rust library and CLI. A host assembles and projects a Smithy
model. Both [the CLI](../usage/rust-run.md) and [embedded callers](../usage/rust-embedding.md)
give the generator a Smithy 2.0 JSON AST and language settings. The library
returns a complete set of artifacts and warnings or a diagnostic. The host
owns publication.

## Codegen pipeline

<!-- architecture-pipeline.mmd:start -->
```mermaid
%%{init: {"flowchart": {"curve": "basis"}}}%%
flowchart LR
    Smithy["Smithy model<br/>you author"]
    Plugin["Rust library or stdin CLI"]
    IR["Intermediate representation<br/>SQL IR · HTTP IR · shared types"]

    subgraph python["Python"]
        PyMigrations["Schema migrations<br/>Postgres · SQLite"]
        PySql["SQL repositories"]
        PyServer["HTTP server<br/>FastAPI"]
        PyClient["HTTP client<br/>HTTPX · HTTPX2"]
    end

    subgraph typescript["TypeScript"]
        TsClient["HTTP client<br/>fetch · axios"]
    end

    subgraph rust["Rust"]
        RsClient["Async JSON client<br/>reqwest"]
    end

    Smithy --> Plugin --> IR
    IR --> PyMigrations
    IR --> PySql
    IR --> PyServer
    IR --> PyClient
    IR --> TsClient
    IR --> RsClient
```
<!-- architecture-pipeline.mmd:end -->

### Pipeline stages

See [Rust generator architecture](rust-generator.md#stage-boundaries) for the
source map. Choose the guide for the contract you're changing:

| Contract | Guide |
| --- | --- |
| Trait definitions used during model assembly | [Trait models](rust-traits.md) |
| Service selection, bindings, authentication and wire formats | [HTTP architecture](http-architecture.md) |
| Async reqwest client output | [Rust client templates and tests](rust-http-client.md) |
| Schema, migrations, queries and Python repositories | [SQL architecture](sql-architecture.md) |
| Exporting a separate transformed model | [OpenAPI staging](rust-openapi.md) |
| Generated files, naming, templates and fixtures | [Template authoring](template-authoring.md) |

### Language-neutral codegen (planner and strategies)

[The planner](../../rust/generator/src/planner.rs) selects services for each
output entry, follows reachable models and lowers them to neutral types.
[Deck composition](../../rust/generator/src/deck.rs) combines shared outputs,
selected variants and overrides. Bindings expand into concrete paths and
renderer views. The view retains the full projection so a renderer can
resolve a referenced type even when the file covers just one tag or model.

Two entries resolving to the same path in one plan are an error. Separate
passes can share a helper at the same path if its bytes match. Conflicting
content and file/directory conflicts fail generation before publication.

## Template precompilation

Cargo compiles bundled Askama templates with their Rust renderers and
embeds the decks and static assets. The CLI checks and interprets
[external templates](../usage/rust-custom-templates.md) at generation time.
See [template authoring](template-authoring.md) for both source layouts.

For the previous plugin and module graph, see the
[v0.12.1 architecture](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/architecture.md).
