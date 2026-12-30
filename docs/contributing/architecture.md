# Architecture

Smithplates consumes a projected model, not Smithy source. The host owns
assembly. The Rust generator returns files and warnings or a diagnostic.
The CLI or embedding host decides how to publish the files.

## Codegen pipeline

<!-- architecture-pipeline.mmd:start -->
```mermaid
%%{init: {"flowchart": {"wrappingWidth": 230, "nodeSpacing": 24, "rankSpacing": 30}}}%%
flowchart TD
    inputs["Application IDL + trait imports"]
    host["Smithy host<br/>Assemble, validate, project"]
    ast["Smithy 2.0 JSON AST"]
    code["Rust library or stdin CLI<br/>Validate settings, plan, render"]
    sql["SQL migrations<br/>SQLite / PostgreSQL<br/>Python repositories<br/>Java JPA entities"]
    http["Python FastAPI server<br/>HTTP clients:<br/>Python HTTPX / HTTPX2<br/>TypeScript fetch / axios<br/>Rust async reqwest"]
    stage["smithplates --openapi<br/>Transform a copy"]
    exportSpec["Second Smithy build<br/>OpenAPI plugin"]
    inputs --> host --> ast
    ast --> code
    code --> sql
    code --> http
    ast --> stage
    stage -->|model.json| exportSpec
```
<!-- architecture-pipeline.mmd:end -->

Java Smithy can assemble **any** target. It is not the Java entity renderer.
Likewise, `--openapi` stages Smithy JSON, not an OpenAPI document. It cannot
change the model seen by sibling plugins in the first build.

### Pipeline stages

Trace the first place where the result differs from what you expected:

| Symptom | Inspect | Verify |
| --- | --- | --- |
| Unknown trait or wrong applied value | [Imports and trait checks](rust-traits.md) | [Clean assembly](rust-traits.md#reproduce-the-clean-builds) |
| Correct projection, wrong service or missing files | [Selection and planning](rust-generator.md#stage-boundaries) | [Split-output tests](testing.md#unit-tests) |
| Wrong table, migration, repository or entity | [SQL extraction](sql-architecture.md) and [Java mappings](../usage/java-jpa.md) | [Database and entity harnesses](integration-tests.md#coverage) |
| Wrong request, response or operation group | [HTTP validation and renderers](http-architecture.md) | [Wire tests](http-architecture.md#test-coverage) |
| Right operation, wrong file or text | [Deck and renderer](template-authoring.md) | [Golden comparison](testing.md#golden-render-tests) |
| Wrong exported schema or status | [OpenAPI transform](../../rust/generator/src/openapi.rs) | [Compare the second build](rust-openapi.md) |

### Language-neutral codegen (planner and strategies)

The [planner](../../rust/generator/src/planner.rs) validates feature contracts,
then selects services and operations per output entry. It lowers reachable
shapes to neutral types without discarding the full projection. A renderer
may need a type from another namespace even when it emits no file for it.

An output deck describes which files to produce. The language strategy
supplies names and type spellings. A binding sets the scope of one render:
for example, one client per service or one model file for a whole group.
SQL migrations come from the schema, not a service binding. Java entity
jobs use physical tables and need no service when unfiltered.

## Provider boundaries

Separate repositories when the model contract has independent consumers
or a renderer has its own toolchain and release cadence. A repository with
only a library for generator authors can ship that library alongside its
canonical Smithy model. The registry distributes the IDL or executable;
consumers need no compiler to run a generator.

| Package | Owns | Consumed by |
| --- | --- | --- |
| `Smithplates` | Projection normalization, output planning, checked templates, composition and publication | The central invocation and embedded generators |
| `smithplates-cli` | Command traits, argument bindings, validation and command metadata | CLI renderers |
| `smithplates-cli-rust` | Rust types, clap parser, handler injection and adapters for selected routes and queries | Applications implementing or adapting handlers |
| `smithplates-capn-proto-core` | Schema identity, field ordinals and language-independent schema planning | Wire format renderers |
| `smithplates-capn-proto-rust` | Rust readers, writers and consumer build files | Rust applications exchanging binary messages |

### Invocation

The host resolves explicitly pinned releases, verifies their assets and
requests approval for execution. Each provider receives the same projection
and only its own settings. The host checks each result and exposes a private
directory containing one subtree per provider ID via `SMITHY_PROVIDER_OUTPUTS`
to the central executable. This variable carries a directory of data.
Smithplates never starts an executable from that directory.

[`Composition`](../../rust/generator/src/providers.rs) validates
[the selection](../usage/configuration.md#installed-providers) and accepts
bytes from a host callback. The [CLI adapter](../../rust/generator/src/staged.rs)
reads those bytes with a combined limit of 16,384 entries and 128 MiB.
The ordinary planner checks duplicate paths and file/directory conflicts
before the CLI publishes once. The host owns its final copy into the build
manifest. These checks do not sandbox installed programs.

### Moving the remaining generators

1. Establish a shared conformance suite for the installed and bundled
   versions. Compare paths, contents, warnings, failing cases and editable
   templates. Keep the same names and relative paths for existing settings.
2. Extract HTTP bindings and SQL schema/query analysis as separate model
   contracts when the first independent renderer needs them. Each IDL must
   have one publisher. Move imports and declare exact prerequisites in the
   same migration to prevent duplicate trait definitions.
3. Start with a self-contained renderer, such as the TypeScript HTTP client.
   Keep fetch and axios in one package. Treat the Rust HTTP client and the
   Java JPA renderer as independent packages when they pass the same suite.
4. Keep Python model naming, validation and telemetry shared across its
   HTTP and SQL outputs. Move HTTP clients and servers together until their
   common model files can be generated once. Keep SQLite and PostgreSQL
   together with the SQL renderer: both depend on the same query plan,
   seed data and migrations. An extra package per driver would require
   coordinated releases for each schema change.

Keep bundled implementations available during the transition. Switch a
target only after its installed output matches the compatibility suite.
Rollback restores the last accepted dependency set and settings. Preserve
the independent reference generators, offline CLI checks and clean builds
throughout the migration.

## Template precompilation

Cargo compiles bundled Askama pages against Rust views. The generator
checks and interprets [external templates](../usage/rust-custom-templates.md)
at runtime. Both paths feed the same artifact set. For path conflicts and
publication guarantees, see [generator boundaries](rust-generator.md#publication).
