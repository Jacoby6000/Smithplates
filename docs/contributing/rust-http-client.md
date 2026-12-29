# Change the generated Rust client

The Rust **target** produces a module for an existing crate, not a Cargo
project. Keep it async, JSON-only and limited to one selected service per
output entry. Check the [supported subset](../usage/rust-http-client.md)
before relaxing a rejection.

## Renderer

| Change | Edit | Check |
| --- | --- | --- |
| Supported traits, types or references | [capabilities.rs](../../rust/generator/src/reqwest/capabilities.rs) | Walk original references through collection aliases. Reject recursion, unsupported bindings and collisions after naming, including across namespaces. |
| Method arguments, wire bindings or errors | [client.rs](../../rust/generator/src/reqwest/client.rs) and [auth.rs](../../rust/generator/src/reqwest/auth.rs) | Preserve operation and service errors, response headers and credential alternatives. |
| Serde models or names | [reqwest.rs](../../rust/generator/src/reqwest.rs), [base configuration](../../templates/rust/base_config.json) and [Askama pages](../../rust/generator/templates/reqwest/) | Keep the grouped model file flat. Check escaped identifiers against wire names. |
| Runtime or module layout | [Client deck](../../templates/rust/src/http/client/outputs.json) and [models deck](../../templates/rust/src/http/models/outputs.json) | Render `client.rs` per service and `models.rs` per group. Copy `mod.rs`, `runtime.rs` and `http_problem.rs` verbatim. |

Both `client.ssp` and `models/models.ssp` enter `render_checked`. Validate
and build the client before choosing a page. A models-only job must not
accept a service the client rejects. If resolved operations use authentication,
protect HTTP sources before accessing the page cache, even when a SQL deck
requested the render.

## Tests

1. Add a small accepted or rejected shape to the
   [renderer tests](../../rust/generator/src/reqwest/tests.rs). The `reject`
   helper checks the diagnostic for both pages. Run from `rust/`:

   ```bash
   cargo test --locked -p smithplates --lib reqwest::
   ```

2. From the repository root, check the [JSON fixture](../../templates/rust/tests/http-json-client-api/)
   without running the harness:

   ```bash
   ./scripts/run-template-golden-tests.sh 'rust/http-json-client-api'
   ```

   Review [pinned differences](rust-parity.md) before editing expected output.

3. Add a [Tokio loopback test](../../language-test-harnesses/rust/tests/client.rs)
   for wire changes. Run `./validate --target rust` from the root. It compares
   output, stages the module, runs rustfmt and Clippy, then checks and tests
   the generated client with the [harness toolchain](../../language-test-harnesses/rust/rust-toolchain.toml).
   `./validate lint --target rust` checks formatting and Clippy on tracked
   files. The test runner requires staged output. To reuse a successful
   comparison, set `REPORT` to the printed `Report:` path and run
   `scripts/parity/run-harnesses.sh "$REPORT" rust`.

For a binding change, assert the request seen by the server **and** the
typed response. Reuse a shape for input and output to catch lost static
request headers. Cover optional nested bodies, success and error payload
wrappers, scalar aliases and service-error headers. A static response
header needs exactly one matching value. Missing, wrong, repeated and
comma-folded values must yield `InvalidBinding` without leaking the value.
