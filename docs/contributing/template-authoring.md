# Template authoring

This guide covers bundled output. For a consumer-owned deck, see
[custom templates](../usage/rust-custom-templates.md) and
[inspecting a planned file](../usage/rust-inspect.md).

## Layout

| To change | Edit |
| --- | --- |
| Naming and type syntax | `templates/<language>/base_config.json` |
| Files, paths, bindings and variants | `templates/<language>/src/<feature>/outputs.json` |
| Shared runtime files copied verbatim | Assets beside the deck under `templates/<language>/src/` |
| Data and decisions for a rendered file | [Rust renderer](../../rust/generator/src/) and its tests |
| Generated text | [Bundled Askama templates](../../rust/generator/templates/) |
| Consumer deck examples used in tests | [External template fixtures](../../rust/generator/templates/external/) |

## Template precompilation

The [build script](../../rust/generator/build.rs) embeds decks, base
configurations and verbatim assets. Askama compiles bundled templates with
their typed Rust views. A bundled deck's `.ssp` name is a compatibility
identifier. Follow it through [`planner::render`](../../rust/generator/src/planner.rs)
and the renderer's `#[template(path = ...)]` to find the editable source.
For example, `client.ssp` in the [Rust client deck](../../templates/rust/src/http/client/outputs.json)
selects [client.rs.askama](../../rust/generator/templates/reqwest/client.rs.askama).

External decks use a checked subset of Askama at runtime. They can append,
override or replace outputs and copy static files. See the
[override example](../usage/rust-custom-templates.md#override-or-replace).

Keep Python, TypeScript and Rust pages usable from
[`templateSourcesDirectory`](../usage/rust-custom-templates.md#edit-renderer-sources).
Pass the same view and `#[template]` path to `programs.page`. Declare the
fields and methods used by each page and nested view with `crate::expose!`.
The [interpreter](../../rust/generator/src/external/record.rs) derives
field types from Rust, including empty lists and absent options. Use
`programs.verbatim` for plain helpers. Keep page includes relative to
`rust/generator/templates` and apply formatting after both render paths.
Register new HTTP source directories in [build.rs](../../rust/generator/build.rs).
The generator uses this list to check authenticated and signed HTTP sources
even when a SQL deck requests them. Reqwest also checks the selected
operations' resolved authentication schemes before reusing cached pages
because a SQL output can select a service absent from all HTTP outputs.

After `scripts/rust-parity/project.sh`, run `cargo test --locked --test
embedding -- --ignored` from `rust/`. This compares bundled and interpreted
output across all three languages in the Scala fixtures. The
[paired benchmark](rust-benchmark.md) checks Python source edits and measures
fresh invocations.

## SQL templates

The [Python database deck](../../templates/python/src/db/outputs.json) shares
models and repository protocols across dialects. Select a dialect variant
for driver code, migrations, transaction helpers and generated tests.
See [SQL architecture](sql-architecture.md) for query planning, standalone
enum files and DDL.

## HTTP templates

### Python

The [Python decks](../../templates/python/src/http/) separate shared Pydantic
models, FastAPI routes and protocols, and HTTPX or HTTPX2 clients. Keep
operation bindings consistent across transports. Check both sync and async
clients when changing response handling.

### TypeScript

The [TypeScript decks](../../templates/typescript/src/http/) select fetch
or axios clients and shared models. Include WebSocket fixtures when changing
path handling or model serialization.

### Rust

The [reqwest client](rust-http-client.md) groups models into a flat module.
Test name collisions across Smithy namespaces.

## Validation workflow

1. Run `./validate --target generator` to compile the views and test the
   Rust implementation.
2. Compare the affected [golden cases](testing.md#golden-render-tests).
3. Review expected changes, then run the affected [language harness](testing.md#choosing-what-to-run).

## Adding or updating a golden case

Use a small model in `templates/<language>/tests/<case>/smithy/` and a
`smithy-build.json` alongside that directory. The fixture projector reads
`plugins.smithplates` as the settings object. Successful cases have an
`expected/` tree containing all generated files.

For example, run this from the repository root:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
```

Inspect `python/sql-enums/diff` under the printed report directory.
For intentional changes, copy the reviewed files from that case's `output/`
into `expected/`, remove obsolete files and stage new paths. The comparator
uses Git's tracked file list. Rerun the comparison and check the complete
diff, including shared helpers, migrations and tests.

## Adding a new bundled language or framework

1. Define the supported settings and reject unsupported combinations.
2. Add the deck, naming rules, assets and renderer. Check build-script
   resource discovery and [distribution packaging](rust-distribution.md).
3. Add generator tests, fixtures and a harness that compiles or runs the
   output. Check fixture discovery in the [projection](../../scripts/rust-parity/project.sh)
   and [comparison](../../scripts/rust-parity/compare.sh) scripts.
4. Update the [support matrix](../usage/support.md), configuration and examples.

See [v0.12.1 template authoring](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/template-authoring.md)
for the previous template engine.
