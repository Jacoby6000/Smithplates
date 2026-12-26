# Rust golden fixtures

`http-json-client-api` covers a single catalog service: JSON serde models,
enums/unions/aliases and wire names; labels, repeated queries and request headers;
static/dynamic response headers; document/nested JSON payloads; empty success;
service errors and bearer/header/cookie auth alternatives.

The [expected module](http-json-client-api/expected/src/generated/example/)
includes `mod.rs`, `client.rs`, `models.rs`, `http_problem.rs` and `runtime.rs`.
The [harness](../../../language-test-harnesses/rust/) supplies the crate,
lockfile and toolchain.

Run from the repository root:

```bash
./scripts/run-template-golden-tests.sh 'rust/http-json-client-api'
./validate --target rust
```

The first command compares rustfmt-formatted output with `expected/`.
The second also runs formatting checks, Clippy and loopback HTTP tests on
fresh output. Use `./validate --target plugin` for the generator workspace.
See [how to update goldens](../../README.md#compare-and-update-goldens).
