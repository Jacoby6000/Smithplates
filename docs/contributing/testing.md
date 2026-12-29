# Testing

Use a Rust test to isolate a decision, a golden comparison to check files
and a language harness to check behavior. A matching file tree does not
prove that the generated code compiles or runs.

## Choosing what to run

| Question | First check | Then verify |
| --- | --- | --- |
| Did the generator accept or reject the right input? | [Unit or API test](#unit-tests) | `./validate --target generator` |
| Does the host pass the expected projection? | [Trait assembly](rust-traits.md#reproduce-the-clean-builds) | [Java interoperability](rust-java.md) |
| Did a file, import or path change? | [One golden case](#golden-render-tests) | [Run generated code](integration-tests.md) |
| Do compiled and editable pages agree? | [Embedding tests](../../rust/generator/tests/embedding.rs) | [All projected inputs](rust-generator.md#host-checks) |
| Does Petstore still work? | [Example tests](#example-tests) | Compare the regenerated tree and run the affected client against the server |
| Can readers still follow the guide? | [Links and embeds](docs-maintenance.md) | [Runnable tutorials](docs-maintenance.md#avoid-drift) |

Use the [target and tool list](../../CONTRIBUTING.md#validate-a-change)
for the full suite. Run `./validate` and script paths from the repository root.

## Unit tests

Run one line from `rust/`. Module filters select library tests; `--test`
selects a binary under [generator/tests](../../rust/generator/tests/).

```bash
cargo test --locked -p smithplates --lib neutral::
cargo test --locked -p smithplates --lib http_validate::
cargo test --locked -p smithplates --lib ddl::
cargo test --locked -p smithplates --lib sql_ir::
cargo test --locked -p smithplates --test sql_uuid
cargo test --locked -p smithplates --test jpa
cargo test --locked -p smithplates --test split
cargo test --locked -p smithplates --test embedding
cargo test --locked -p smithplates --test cli
```

Check that the intended tests actually ran. For a regression, assert the
specific artifact or diagnostic. For a failed CLI run, also check that no
partial files appeared. Keep Java-dependent cases out of the default suite.

To reproduce `./validate --target generator` one step at a time, run from
`rust/`:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Golden render tests

From the root, choose a fixture, a quoted glob or all cases:

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh 'typescript/*'
./scripts/run-template-golden-tests.sh
```

The [runner](../../scripts/run-template-golden-tests.sh) builds the checkout's
CLI. [Projection](../../scripts/rust-parity/project.sh) audits the pinned
references and assembles **all** fixtures into `rust/target/fixtures/`.
Only [comparison](../../scripts/rust-parity/compare.sh) applies the glob.
Expect `PASS` for each selected case and `0 failed out of` a nonzero count.

| Failure | Where to look |
| --- | --- |
| Before `Report:` | Check build tools, the [reference audit](rust-parity.md) and every changed model, even outside the glob. |
| No matches | Use `language/case`, not the path to `smithy/`. Quote wildcards. |
| Generation failed | Under the printed `Report:` directory, open `language/case/stderr` and `status`. [Replay the projected inputs](rust-parity.md#find-the-first-difference). |
| Wrong files | Compare `expected.paths` and `actual.paths` in that case. The expected list comes from Git, not a directory scan. |
| Formatting or content changed | Read `format.log`, `diff` and `output/`. The comparator applies Ruff to Python and rustfmt to Rust. Some pinned cases use reviewed differences. |

[Project.java](../../scripts/rust-parity/Project.java) disables Smithy
validation for compatibility fixtures. A passing golden cannot replace a
[validated host build](rust-java.md). For intentional changes, follow the
[fixture update procedure](template-authoring.md#adding-or-updating-a-golden-case).

## Dialect integration tests

Use `./validate --target python/db/sqlite` for a local database check without
Docker. To execute **fresh** generated repositories, use the
[full Python harness](integration-tests.md#run), not the dialect filter.

## Example tests

Save changes under `example/` first. The [builder](../../scripts/run-example-build.sh)
replaces generated trees, even for `lint`. Edit `smithy-build.json.template`
instead of the rendered build file.

- `./validate --target examples/typescript` rebuilds the client, type-checks
  it and runs its tests. To exercise the live Python server too, rebuild both
  projects with `./validate --target examples`, then run
  `(cd example/tests && ./run-tests.sh typescript python)`.
- `./validate --target examples/python` runs sync, API, WebSocket and
  database tests, then shared HTTP scenarios with the Smithplates and
  OpenAPI Generator Python clients. For an export-only diff, use
  [OpenAPI staging](rust-openapi.md) before regenerating the reference.

Inspect `git status --short -- example` and `git diff -- example`. Explain
any new, changed or missing files rather than accepting regeneration by default.

## CI

The [generator workflow](../../.github/workflows/rust-generator.yml) runs on
pull requests and pushes to `main`. Beyond local validation it checks host
parity, tutorials, [offline installation](rust-distribution.md) and Petstore
with the packaged executable. Reproduce a failure with that step's binary,
inputs and environment, not just the nearest `./validate` target.
