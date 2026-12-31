# Change the generated Rust client

The [Rust provider](https://github.com/Smithplates/smithplates-http-rust)
produces source for an existing crate, not a Cargo project. Keep one
selected service per output entry and preserve the default async reqwest
API. Check the [GET subset](../usage/rust-http-client.md#get-payloads)
separately from [ordinary JSON operations](../usage/rust-http-client.md#supported-subset-and-explicit-exclusions).

## Renderer

| Change | Edit | Check |
| --- | --- | --- |
| Client selection and wire limits | HTTP core [settings](https://github.com/Smithplates/smithplates-http-core/blob/main/src/settings.rs) and [capabilities](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate/capabilities.rs) | Reject conflicting selectors and invalid payloads before publication. Check each selected group, including models-only output. |
| Typed GET inputs and requests | [Bindings](https://github.com/Smithplates/smithplates-http-rust/blob/main/src/bindings.rs) and [request page](https://github.com/Smithplates/smithplates-http-rust/blob/main/templates/bindings/requests.rs.askama) | Resolve label order and greediness per operation, not per input. Check URL encoding, header defaults, expected status and payload kind. |
| Async models, credentials and errors | [reqwest adapter](https://github.com/Smithplates/smithplates-http-rust/tree/main/crates/reqwest/src) and [pages](https://github.com/Smithplates/smithplates-http-rust/tree/main/templates/reqwest) | Keep flat serde models. Reject recursion and naming collisions across namespaces. Preserve service and operation errors, headers and auth alternatives. |
| Blocking calls | [ureq page](https://github.com/Smithplates/smithplates-http-rust/blob/main/templates/ureq/client.rs.askama) and [runtime](https://github.com/Smithplates/smithplates-http-rust/blob/main/crates/ureq/src/runtime.rs) | Preserve binary bytes, bound reads, reject redirects and keep credentials out of diagnostics. |
| Module layout | [Client and model decks](https://github.com/Smithplates/smithplates-http-rust/tree/main/resources/rust/src/http) | Compare [aggregate mirrors](../../templates/rust/src/http/) and [page copies](../../rust/generator/templates/) with the same revision. |

The [Rust provider](https://github.com/Smithplates/smithplates-http-rust/blob/main/src/lib.rs)
dispatches on the `bindings`, `ureq.sync` or `reqwest` deck variant. Bindings-only
output is a single `bindings.rs`. Blocking output adds `client.rs`,
`runtime.rs` and `mod.rs`. Reqwest embeds the GET constructors in `client.rs`
when needed and keeps its existing file layout. Validate both reqwest
pages before rendering. Protect authenticated HTTP sources before page
cache access, even when a SQL deck requests the render.

## Tests

1. In the Rust provider, add an accepted or rejected shape to the
   [provider tests](https://github.com/Smithplates/smithplates-http-rust/blob/main/tests/provider.rs)
   or [reqwest tests](https://github.com/Smithplates/smithplates-http-rust/blob/main/crates/reqwest/src/tests.rs).
   From that repository's root, run the workspace tests and [client suite](https://github.com/Smithplates/smithplates-http-rust/blob/main/tests/clients.sh).
   The script needs `sha256sum` and replaces `target/clients/`.

   ```bash
   cargo test --workspace --locked
   bash tests/clients.sh
   ```

   The [request-only consumer](https://github.com/Smithplates/smithplates-http-rust/blob/main/tests/bindings/consumer.rs)
   must compile without dependencies. Compare the [blocking](https://github.com/Smithplates/smithplates-http-rust/blob/main/tests/sync/tests/payload.rs)
   and [async](https://github.com/Smithplates/smithplates-http-rust/blob/main/tests/reqwest/tests/payload.rs)
   loopback cases on freshly generated files. Check exact limits, truncation,
   redirects and error redaction. Keep Tokio and reqwest out of the sync tree.

2. In the aggregate, [update pins and mirrors](rust-distribution.md#update-provider-pins).
   From the root, check the [JSON fixture](../../templates/rust/tests/http-json-client-api/)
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
