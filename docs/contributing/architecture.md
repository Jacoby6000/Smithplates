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
    code["Smithplates library or stdin CLI<br/>Compose linked generators"]
    sql["SQL core: schema and migrations<br/>Python repositories<br/>Java JPA entities"]
    http["HTTP core: checked operations<br/>Python FastAPI and HTTPX / HTTPX2<br/>TypeScript fetch / axios<br/>Rust reqwest, ureq or bindings"]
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
| Wrong exported schema or status | [OpenAPI transform](https://github.com/Smithplates/smithplates-http-core/blob/main/src/openapi.rs) | [Compare the second build](rust-openapi.md) |

### Language-neutral codegen (planner and strategies)

The [aggregate planner](../../rust/generator/src/planner.rs) calls the SQL
and HTTP planners in process. They validate feature contracts before
filtering output. [Codegen core](https://github.com/Smithplates/smithplates-codegen-core)
lowers reachable shapes to neutral types without discarding the full
projection. A renderer may need a type from another namespace even when
it emits no file for it.

An output deck describes which files to produce. The language strategy
supplies names and type spellings. A binding sets the scope of one render:
for example, one client per service or one model file for a whole group.
SQL migrations come from the schema, not a service binding. Java entity
jobs use physical tables and need no service when unfiltered.

## Provider boundaries

Change a renderer in its own repository. The source links below follow
`main`; for an exact build, use the revisions in [Cargo.lock](../../rust/Cargo.lock).

| Repository | Owns |
| --- | --- |
| [Smithplates](../../rust/) | Public `Generator`, five-import trait adapter, `rust/traits/models` mirrors, CLI wiring, explicit composition, compatibility tests and distribution |
| [smithplates-codegen-core](https://github.com/Smithplates/smithplates-codegen-core) | Projection preparation, neutral types, naming, deck expansion, checked templates, inspection, artifact checks and CLI staging |
| [smithplates-http-core](https://github.com/Smithplates/smithplates-http-core) | Three HTTP IDLs and model package, supplemental checks, settings, checked operations, capability checks, planning and OpenAPI transform |
| [smithplates-http-python](https://github.com/Smithplates/smithplates-http-python) | `python.http`: Pydantic models, FastAPI, HTTPX, HTTPX2, WebSockets and HTTP Python telemetry |
| [smithplates-http-typescript](https://github.com/Smithplates/smithplates-http-typescript) | `typescript.http`: models, Fetch, axios and WebSockets |
| [smithplates-http-rust](https://github.com/Smithplates/smithplates-http-rust) | `rust.http`: request bindings, models, async reqwest and blocking ureq |
| [smithplates-sql-core](https://github.com/Smithplates/smithplates-sql-core) | Two SQL IDLs and model package, supplemental checks, settings, physical schema, queries, DDL and forward migrations |
| [smithplates-sql-python](https://github.com/Smithplates/smithplates-sql-python) | `python.sql`: models, `sql_protocol`, repositories, transactions, tests, migration runners and SQL Python telemetry |
| [smithplates-jpa-java](https://github.com/Smithplates/smithplates-jpa-java) | `java.sql`: entity names, mappings, deck and page |

Each of the five language generators exposes a Rust library and a
[single-target executable](../usage/rust-run.md#run-one-generator).
The aggregate links the libraries, not the executables. Feature cores
depend on codegen core, not on a renderer or the aggregate. Don't add a
dependency from SQL Python to HTTP Python for shared names or helpers.
SQL Python owns the `smithplates-sql-python-settings` Rust crate. The Java
executable uses it to report invalid fields in shared settings before it
requires one `java.sql` target. This adds no Python renderer or runtime to Java.

HTTP and SQL feature cores own the canonical trait model bytes and their
model-only packages. Standalone provider release packages depend only on those
feature-core model packages: the three HTTP providers require
`Smithplates/smithplates-http-core:v0.1.0` (`smithplates-http-models` 0.1.0)
and `smithplates-sql-python`/`smithplates-jpa-java` require
`Smithplates/smithplates-sql-core:v0.1.0` (`smithplates-sql-models` 0.1.0).
No standalone provider depends on `Smithplates/Smithplates` or installs the
aggregate executable. Runtime libraries stay separate application
prerequisites. The guarded provider `Release` workflows build, stage, validate
and offline-smoke their own binaries; publish and registry-request jobs remain
disabled unless the existing release guards and environments are approved.
[`provider_packages.py`](../../scripts/distribution/provider_packages.py) and
[`test_provider_packages.py`](../../scripts/distribution/test_provider_packages.py)
verify workflow dependency declarations, manifests, dependency graphs and
offline feature-isolated generation, rejecting missing, tampered, rehashed or
version-mismatched model packages before execution.

`smithplates-traits` owns only the five-import adapter (`MODELS`, `VERSION` and
combined `validate_trait`) and the checked `rust/traits/models` mirrors;
distribution model lists follow the feature-core package order. The
deterministic parity tests in
[`test_model_packages.py`](../../scripts/distribution/test_model_packages.py)
and [`test_manifest.py`](../../scripts/distribution/test_manifest.py) build
feature-core-style packages from that mirror or accept staged package
directories, then compare mirror, package and distribution inventory/manifest
names, order, sizes and SHA-256 digests. They reject missing, duplicate,
extra, renamed, altered or tampered copies and mismatched package metadata;
`check_mirrors` in [package.py](../../scripts/distribution/package.py)
continues to compare provider source trees, including provider-owned telemetry
resources. For rollback, [revert the full integration](rust-distribution.md#update-provider-pins)
and restore matching distribution assets and provider prerequisites.

### Invocation

For bundled output, the caller supplies the projected model and language
settings. No provider installation or discovery is involved. Keep
filesystem-only languages on the [custom deck path](../usage/configuration.md#templatedirectory-full-deck-replacement).

For **additional** providers, the [CLI model](https://github.com/Smithplates/smithplates-cli)
defines argument bindings for the [Rust clap generator](https://github.com/Smithplates/smithplates-cli-rust).
The [Cap’n Proto model](https://github.com/Smithplates/smithplates-capn-proto-core)
defines schema identity and field ordinals for the [Rust codec generator](https://github.com/Smithplates/smithplates-capn-proto-rust).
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

### Check a combined build

- Validate migration locations across languages before dispatch. For a
  language with both features, extract SQL and check HTTP before loading
  pages. A SQL include must not bypass HTTP source protection.
- Insert DDL, runtime files and rendered pages through one checked tree.
  Identical shared helpers or DDL appear once. Check Python enum modules
  for shadowing **after** adding host-supplied files.
- Compare [standalone and aggregate results](rust-generator.md#host-checks)
  before [changing pins and mirrors](rust-distribution.md#update-provider-pins).
  Never patch the aggregate copy alone.

## Template precompilation

The linked crates supply compiled Askama pages and runtime assets. The
[aggregate copies](template-authoring.md#layout) support testing, packaging
and page edits. The generator checks and interprets [external templates](../usage/rust-custom-templates.md)
at runtime. Both paths feed the same [checked output tree](rust-generator.md#publication).
