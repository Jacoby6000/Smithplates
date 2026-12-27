# Rust workspace layout

The [Cargo workspace](../rust/Cargo.toml) has two members. Run Cargo from
`rust/` for the [pinned toolchain](../rust/rust-toolchain.toml). From the
repository root, `./validate --target generator` checks both crates.
`./validate --target rust` exercises the generated reqwest client.
See [validation targets](../CONTRIBUTING.md) and the [pipeline diagram](../docs/contributing/architecture.md).

## Crates and entry points

- [`smithplates-traits`](../rust/traits/) exposes the [Smithy IDLs](../rust/traits/models/)
  through `MODELS` and provides supplemental trait validation. The host imports
  these models during assembly. See [trait packaging](../docs/contributing/rust-traits.md).
- [`smithplates`](../rust/generator/) provides the generator library and CLI.
  [`lib.rs`](../rust/generator/src/lib.rs) owns `Generator`, `Generation`,
  `Diagnostic` and the renderer `View`. [`main.rs`](../rust/generator/src/main.rs)
  handles stdin, process arguments, Smithy environment variables and publication.
  [`openapi`](../rust/generator/src/openapi.rs) transforms a separate projection
  for [OpenAPI export](../docs/contributing/rust-openapi.md).

## Where to change generation

Modules below live in [`rust/generator/src/`](../rust/generator/src/).
Start with the [stage boundaries](../docs/contributing/rust-generator.md#stage-boundaries)
when a change crosses features.

| Concern | Modules and reference |
| --- | --- |
| Settings, selectors, defaults | `settings`, `settings/outputs`; [consumer configuration](plugin-consumer-config.md) |
| Projection, shared types, naming | `model`, `neutral`, `strategy`; [codegen core](codegen-core.md) |
| Artifact selection, paths, dispatch | `deck`, `planner`, `external`; [output decks](codegen-output-deck.md) |
| HTTP contracts and Python output | `http_validate`, `py_models`, `py_bindings`, `fastapi`, `httpx`; [HTTP architecture](../docs/contributing/http-architecture.md) |
| TypeScript client and models | `ts_client`, `ts_models`; [client and model decks](../templates/typescript/src/http/) |
| Rust client, capabilities and flat models | `reqwest`; [client checks](../docs/contributing/rust-http-client.md) |
| SQL schema, queries and Python output | `ddl`, `sql_ir`, `sql_models`, `sql_repo`, `sql_support`; [SQL change map](../docs/contributing/sql-architecture.md#change-map) |

## Template sources and packaging

- [`templates/`](../templates/) holds each language's `base_config.json`,
  `src/` decks and verbatim assets, and `tests/` fixtures.
  [`build.rs`](../rust/generator/build.rs) prefers `rust/generator/resources/`
  when present in a source distribution. It generates `OUT_DIR/assets.rs`
  with `include_bytes!` for the base configs and `.json`, `.py`, `.pyi`,
  `.ts` and `.rs` files under each bundled `src/`. Check both discovery and
  [distribution packaging](../docs/contributing/rust-distribution.md) when
  adding a language or asset extension.
- Cargo compiles [bundled Askama sources](../rust/generator/templates/) with
  typed Rust views. Trace a bundled `.ssp` identifier from its deck through
  [`planner::render`](../rust/generator/src/planner.rs) to the renderer's
  `#[template(path = ...)]`. See [template authoring](../docs/contributing/template-authoring.md).
- [`templates/external/` inside the generator crate](../rust/generator/templates/external/)
  holds consumer fixtures for the runtime interpreter. See [golden tests](golden-template-tests.md)
  for how the projector selects them and how to verify fresh output.
