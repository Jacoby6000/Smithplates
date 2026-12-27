# Rust client templates and tests

The bundled Rust target emits an async reqwest JSON client for one selected
service per output entry. Consumers include `mod.rs` in an existing crate.
See [Rust async HTTP clients](../usage/rust-http-client.md) for dependencies,
credentials, wire behavior and exclusions.

## Renderer

- The [client deck](../../templates/rust/src/http/client/outputs.json) selects
  `client.rs` per service and copies `mod.rs` and `runtime.rs`. The
  [models deck](../../templates/rust/src/http/models/outputs.json) groups all
  models into `models.rs` and copies `http_problem.rs`.
- [Capability checks](../../rust/generator/src/reqwest/capabilities.rs) walk
  original references, including collection aliases. Both render paths
  reject recursion, unsupported traits and collisions after naming. Flat
  model names must be unique across namespaces.
- [`reqwest.rs`](../../rust/generator/src/reqwest.rs) and its
  [client builder](../../rust/generator/src/reqwest/client.rs) supply the
  [Askama templates](../../rust/generator/templates/reqwest/). Naming and
  type rules live in [base_config.json](../../templates/rust/base_config.json).

## Tests

Run `cargo test --locked -p smithplates --lib reqwest::` from `rust/` for
[renderer tests](../../rust/generator/src/reqwest/tests.rs). From the
repository root:

```bash
./scripts/run-template-golden-tests.sh 'rust/http-json-client-api'
./validate --target rust
```

The first command compares only the [client fixture](../../templates/rust/tests/http-json-client-api/).
The second includes comparison and runs rustfmt, Clippy, locked Cargo
checks and [Tokio loopback tests](../../language-test-harnesses/rust/tests/client.rs)
on staged output. The [client toolchain](../../language-test-harnesses/rust/rust-toolchain.toml)
is pinned separately from the [generator toolchain](../../rust/rust-toolchain.toml).

For a new binding, add rejection cases and a wire test. Preserve static
request headers when the input shape also serves as output. Check success
and error payload wrappers, service-error headers, scalar aliases and
optional nested bodies. Static response headers require exactly one
matching value; missing, mismatched, repeated and comma-folded values
must yield redacted `InvalidBinding` diagnostics.

For the previous renderer, see [v0.12.1 Rust client tests](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/rust-http-client.md).
