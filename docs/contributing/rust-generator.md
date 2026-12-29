# Rust generator architecture

The Cargo workspace lives under `rust/`. Run these commands there:

```sh
cargo test --workspace --locked
cargo run --locked -p smithplates --example embed
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
```

The default tests consume in-memory projections. Java Smithy is an optional
test host. See [the compatibility baseline](rust-parity.md) for projection,
reference files and language-specific formatting. To compare the two Rust
entry points after projecting the fixtures, run from `rust/`:

```sh
cargo test --locked --test embedding -- --ignored
SMITHY_BIN=smithy cargo test --locked --test cli -- --ignored
```

The CLI tests also need `uv` for the locked Python harness.
`java_query_timestamps_reach_httpx` validates a [timestamp query model](../../rust/generator/tests/query_timestamps.smithy)
with Java Smithy. For HTTPX and HTTPX2 it runs `mypy --explicit-package-bases`
on the entire fresh package with the locked harness configuration, then
checks repeated queries with path labels, remapped enums, unions, modeled
errors, empty and header-only outputs, binary and streaming responses, and
HTTP failures with sync and async `MockTransport` clients. The operation's `ResponseBinding`
uses the same return types as the method, excluding the streaming iterator
handled by the transport. Each model validator must satisfy that binding's
return type under strict mypy. Typed and dynamic parsers share one validator
mapping per model. Operations share a typed binding when the success variant
(including headers), blob handling, extra 204 and ordered error IDs match.
Distinct bindings with the same ordered list of multiple errors share a
type alias and validator map. Each binding keeps its own status lookup.
Custom response pages that use `binding.annotation` or `binding.mapping`
must emit `error_sets` before the bindings. `binding.validators` still
lists individual models in response order.
The client reuses `py_bindings::response::success` without rebuilding errors.
`py_bindings::response_key` uses the Smithy name except
for `__empty__`, which needs its full shape ID to distinguish it from `None`.
The test checks reverse lookup with and without 204 and exercises names that
overlap the public parser, binding class and exception. It also checks
`Files` and `Search` with strict mypy, compares filtered client output and
[exercises FastAPI and OpenAPI](../../rust/generator/tests/module_names.py).
`Strategy::python_http` reserves model classes across the full projection
before filtering. Use `class` for [HTTP model imports](../usage/http-plugin.md#python-model-imports)
and annotations, `base_class` for non-model declarations and the Smithy
name for response keys. SQL uses the unmodified language strategy.
Keep this case separate from the pinned `http-httpx-mixed-input-bindings-api`
projection, whose outer `@timestampFormat` fails Smithy validation.

The [model import check](../../rust/generator/tests/paths.py) loads `__path__`
and a nested model in both orders in fresh interpreters before loading the
FastAPI app or client. `Strategy::python_http` reserves filenames from the
full projection so service filters cannot change the escaped module name.
Use `Strategy::file` for both output paths and imports. SQL uses its own
strategy.

## Stage boundaries

| Owner | Input and responsibility |
| --- | --- |
| `traits` | Provides the [data-only trait models](rust-traits.md) for assembly and supplemental provider checks. |
| `generator/src/main.rs` | Parses process arguments, reads a projection from stdin, selects the project root and publishes validated artifacts. |
| `generator/src/lib.rs` | Exposes the [in-process API](../usage/rust-embedding.md) and typed renderer view. Hosts choose their own artifact sink. |
| `settings` | Checks language configuration, selectors and dialects. Resolves telemetry defaults separately for each target. |
| `model` | Normalizes projected shapes, supplies missing prelude types, walks nested resources, selects services and computes model reachability. |
| `neutral` | Lowers the selected shapes into ordered fields, named types, traits, aliases and operations. Validates references and collects direct type uses. |
| `http_validate`, `ddl` | Check HTTP contracts and SQL table structure. DDL uses dependency order before writing dialect-specific statements. |
| `strategy`, `deck`, `planner` | Load naming and type rules, compose `outputs.json`, expand bindings, check relative destinations and coalesce identical files across passes. |
| Language renderers | Receive an artifact view with operation, model or tag selection. Use typed Rust logic and Askama templates. Several renderers still read binding facts directly from the projected shapes. |
| `external` | Parses source templates with `askama_parser`, checks expressions and includes against the binding, and executes the checked program. No build step or executable template code is supplied by users. |
| `openapi` | Transforms a separate copy for the [staged Java OpenAPI export](rust-openapi.md). |

`generator/build.rs` embeds base configurations, decks and verbatim assets.
It reads the source checkout's `templates/` tree or the source distribution's
`generator/resources/` tree. Bundled `.ssp` names in decks are compatibility
identifiers dispatched to Rust renderers. The executable does not read SSP
source. Keep consumer template ports in the test corpus separate from the
bundled assets.

Runtime errors return through `Diagnostic`. Only the CLI inspects Smithy
environment variables or selects an output directory. Keep generation
independent of process state so two hosts can render different projections
in the same process.
