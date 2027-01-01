# Rust workspace layout

The [Cargo workspace](../rust/Cargo.toml) has two members. Run Cargo from
`rust/` for the [pinned toolchain](../rust/rust-toolchain.toml). From the
repository root, `./validate --target generator` checks both crates.
`./validate --target rust` exercises the generated reqwest client.
See [validation targets](../CONTRIBUTING.md) and the [pipeline diagram](../docs/contributing/architecture.md).

## Crates and entry points

- [`smithplates-traits`](../rust/traits/) combines `MODELS` and `validate_trait`
  from [HTTP traits](https://github.com/Smithplates/smithplates-http-core/tree/main/traits)
  and [SQL traits](https://github.com/Smithplates/smithplates-sql-core/tree/main/traits).
  Keep the three HTTP imports before the two SQL imports. The host imports
  the set once. See [trait packaging](../docs/contributing/rust-traits.md).
- [`smithplates`](../rust/generator/) provides the generator library and CLI.
  [`lib.rs`](../rust/generator/src/lib.rs) owns `Generator` and `View` and
  re-exports `Generation` and `Diagnostic` from codegen core. `View` borrows
  the [aggregate strategy](../rust/generator/src/strategy.rs).
  [`main.rs`](../rust/generator/src/main.rs) connects the shared CLI to
  [explicit composition](../rust/generator/src/providers.rs) and inspection.
  [`openapi`](https://github.com/Smithplates/smithplates-http-core/blob/main/src/openapi.rs) transforms a separate projection
  for [OpenAPI export](../docs/contributing/rust-openapi.md).

## Where to change generation

The [aggregate planner](../rust/generator/src/planner.rs) calls five linked
language generators. No provider depends on the aggregate. Start with the
[stage boundaries](../docs/contributing/rust-generator.md#stage-boundaries)
when a change crosses features. Use [Cargo.lock](../rust/Cargo.lock) for
the exact revisions; repository links show the current sources.

| Source | Responsibilities |
| --- | --- |
| [Aggregate](../rust/generator/src/) | [Settings](plugin-consumer-config.md), trait hooks, in-process dispatch, custom languages, host-supplied files and final checks |
| [Codegen core](https://github.com/Smithplates/smithplates-codegen-core) | `model`, `neutral`, `strategy`, [decks](codegen-output-deck.md), `planner`, `external`, generic settings traversal and `cli`; [core guide](codegen-core.md) |
| [HTTP core](https://github.com/Smithplates/smithplates-http-core) | HTTP settings, `http_validate`, checked operations, planner and OpenAPI |
| [HTTP Python](https://github.com/Smithplates/smithplates-http-python) | `py_models`, `py_bindings`, `fastapi`, `httpx`, Python HTTP naming and telemetry; [HTTP change map](../docs/contributing/http-architecture.md#change-map) |
| [HTTP TypeScript](https://github.com/Smithplates/smithplates-http-typescript) | `ts_client`, `ts_models`, client and model decks |
| [HTTP Rust](https://github.com/Smithplates/smithplates-http-rust) | Shared GET bindings, `crates/reqwest`, `crates/ureq`; [client checks](../docs/contributing/rust-http-client.md) |
| [SQL core](https://github.com/Smithplates/smithplates-sql-core) | SQL settings, `ddl`, `sql_ir` and migrations; [SQL change map](../docs/contributing/sql-architecture.md#change-map) |
| [SQL Python](https://github.com/Smithplates/smithplates-sql-python) | `sql_models`, `sql_repo`, `sql_support`, migration policy and runners, SQL telemetry, `sql_protocol` and `settings/` validation shared with JPA |
| [JPA Java](https://github.com/Smithplates/smithplates-jpa-java) | `jpa`, class registry, entity deck and page |

## Template sources and packaging

- The aggregate loads runtime assets from linked crates, not mirrors. Follow
  a bundled `.ssp` key to the provider's renderer and `#[template]` path.
  See [source and mirror locations](../docs/contributing/template-authoring.md#layout).
- Keep [`rust/traits/models/`](../rust/traits/models/), language configs and
  `src/` under [`templates/`](../templates/), and [page mirrors](../rust/generator/templates/)
  byte-identical to the resolved sources. Keep aggregate fixtures under
  `templates/<language>/tests/`. The source archive uses `traits/models/`,
  `generator/resources/` and `generator/templates/`. Update or revert
  [pins, locks and mirrors together](../docs/contributing/rust-distribution.md#update-provider-pins).
- [Cargo tests](../rust/generator/src/planner.rs) compare mirrored resources
  and pages with linked bytes. [`package.py`](../scripts/distribution/package.py)
  uses `cargo metadata` to check the full inventory against the pinned
  source trees, including missing copies and the five IDLs.
- [`templates/external/` inside the generator crate](../rust/generator/templates/external/)
  holds consumer fixtures for the runtime interpreter. See [golden tests](golden-template-tests.md)
  for how the projector selects them and how to verify fresh output.
