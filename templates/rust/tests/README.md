# Rust catalog client fixture

Use [http-json-client-api](http-json-client-api/) to test the async reqwest
client for one service. Smithplates emits a module, not a Cargo project.
The [Rust harness](../../../language-test-harnesses/rust/) owns the crate,
lockfile, pinned toolchain and loopback server.

## Run from the repository root

Use the [comparison tools](../../README.md#compare-and-update-goldens)
and the harness's [Rust toolchain](../../../language-test-harnesses/rust/rust-toolchain.toml)
with rustfmt and Clippy. No Petstore server or Docker is needed.

```bash
./scripts/run-template-golden-tests.sh 'rust/http-json-client-api'
```

Expect `PASS rust/http-json-client-api`. The comparator formats generated
Rust with rustfmt before comparing paths and contents. For `FAIL`, inspect
`rust/http-json-client-api/diff`, `stderr` and `format.log` under `Report:`.
Follow the [reference review rules](../../README.md#review-an-intentional-change)
before changing a golden.

To compile and test fresh output as well, run:

```bash
./validate --target rust
```

Expect `PASS rust run-linters` and `PASS rust run-tests`. The runner stages
the generated module for both Cargo compilation paths, checks formatting,
runs Clippy with warnings denied and runs locked loopback tests. If a direct
script reports a missing fresh module, use the validation command above.
For failures, read `logs/rust-*.log` in the printed `Harness:` directory.
`./validate --target plugin` tests the generator workspace instead.

## Trace a binding

Start with `GetItem` in the [catalog model](http-json-client-api/smithy/smithy-files.smithy)
and the [client settings](http-json-client-api/smithy-build.json).
In `expected/src/generated/example/`, `mod.rs` exposes the module,
`models.rs` defines serde types, `client.rs` builds requests and
`runtime.rs` handles transport. `http_problem.rs` supplies the shared
problem type.

The [hand-written tests](../../../language-test-harnesses/rust/tests/client.rs)
check labels, repeated queries, static and dynamic headers, JSON wire names,
enums, aliases, unions, nested payloads, empty successes, service and
operation errors, and credential alternatives. Keep runtime assertions
there rather than in generated files. See [using the module](../../../docs/usage/rust-http-client.md)
and [developing the renderer](../../../docs/contributing/rust-http-client.md).
