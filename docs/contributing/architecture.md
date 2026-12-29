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

## Template precompilation

Cargo compiles bundled Askama pages against Rust views. The generator
checks and interprets [external templates](../usage/rust-custom-templates.md)
at runtime. Both paths feed the same artifact set. For path conflicts and
publication guarantees, see [generator boundaries](rust-generator.md#publication).
