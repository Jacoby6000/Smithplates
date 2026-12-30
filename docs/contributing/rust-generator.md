# Trace a generator change

Use the [library](../../rust/generator/src/lib.rs) for decisions that must
agree across hosts. Use the [CLI](../../rust/generator/src/main.rs) for
arguments, stdin, environment variables and filesystem publication. Neither
entry point assembles Smithy IDL. Start with the [host projection](rust-traits.md)
if a trait or member is already missing from the input.

## Stage boundaries

Follow a projected Smithy 2.0 JSON AST and the **unwrapped** language settings
through these stages. `Diagnostic.stage` distinguishes `settings`, `model`,
`generation`, `inspection` and sink `output` errors.

| Decision | Source | What to preserve |
| --- | --- | --- |
| Is the configuration valid? | [`Generator::new`](../../rust/generator/src/lib.rs), [settings](../../rust/generator/src/settings.rs) | Check selectors, dialects and supported combinations. Resolve Python telemetry per signal and target before planning. |
| What shapes does the host supply? | [`model::normalize`](../../rust/generator/src/model.rs) | Resolve effective mixins, check traits, supply missing prelude types and use `Unit` for omitted operation sides. Preserve member order. |
| Is the feature contract valid? | [SQL extraction](../../rust/generator/src/sql_ir.rs), [DDL](../../rust/generator/src/ddl.rs), [HTTP validation](../../rust/generator/src/http_validate.rs) | Discover nested resource operations. Check the schema or service before narrowing output. Generate schema and forward migrations independently of service pages. |
| Which types are needed? | [Planner](../../rust/generator/src/planner.rs), [neutral model](../../rust/generator/src/neutral.rs) | Select services and operations per entry, then follow references. Keep resolution-only aliases distinct from emitted models. Preserve effective applied traits and exact numeric values. |
| Which files belong to this entry? | [Deck](../../rust/generator/src/deck.rs), [strategy](../../rust/generator/src/strategy.rs), `Plan::run` | Resolve variants, overrides, target ownership, groups and names before rendering. Check destinations after substitution. |
| What goes into each file? | [Typed pages](../../rust/generator/templates/), [external interpreter](../../rust/generator/src/external.rs) | A `View` keeps the full projection alongside the selected IDs, subject or tag. Some renderers read projected traits directly. [JPA](../../rust/generator/src/jpa.rs) uses a table context instead. |

The CLI passes ownership of the projection to `generate_owned` or `inspect_owned`.
The borrowed methods share the projection when it needs no changes. Both paths
validate shapes in input order and resolve all mixins before applying changes.

For a wrong value, compare the projection with the [planned view](../usage/rust-inspect.md).
`Generator::inspect` returns matching template contexts without evaluating
the templates. It does not verify the resulting code or describe copied
assets, schema SQL or Java entity jobs. `--openapi` follows a
[separate transform](rust-openapi.md), not this renderer path.

## Publication

`Generator::generate` returns a `Generation` containing relative paths,
bytes and warnings. `generate_into` calls the host sink once after success.
Keep host state out of the planner. A failed sink is responsible for its own
rollback. See [embedding](../usage/rust-embedding.md) for the public API.

- Reject duplicate resolved paths within one plan, even if the bytes would
  match. Across passes, keep one copy of identical files. Reject different
  bytes at the same path and file/directory conflicts in either order.
- The CLI stages files before installation. For an existing directory it
  checks destinations, preserves unrelated files and attempts rollback on
  a failed rename. It does not clean stale output. Use a fresh directory
  when checking removals.
- An empty selection can yield an empty library result. The CLI normally
  reports `No files generated`. A warning-free `migrationDiff` run can
  legitimately emit nothing, for example after a documented final drop.

## Host checks

Start in `rust/` with one non-ignored test binary:

```bash
cargo test --locked -p smithplates --test embedding
cargo test --locked -p smithplates --test cli
cargo test --locked -p smithplates --test split
```

Use `embedding` for the sink, edited templates and recovery after errors;
`cli` for process behavior and publication; `split` for service, tag,
namespace and target selection. For checks across hosts, run from the
repository root:

```bash
./scripts/parity/project.sh
(cd rust && cargo test --locked -p smithplates --test embedding -- --ignored)
```

With the [fixture tools](../../CONTRIBUTING.md#tools-by-target), this compares
the library's artifacts with files published by the stdin CLI for all four
languages. It also compares compiled and interpreted pages for Python,
TypeScript and Rust. The collision case must fail without publishing files.
Use [golden comparisons](testing.md#golden-render-tests) to check against the
independent reference, not just another entry point.

For validated Java projections, use Java Smithy CLI 1.71.0 (`smithy` on
`PATH` or `SMITHY_BIN`) and `uv`. From `rust/`:

```bash
cargo test --locked -p smithplates --test cli -- --ignored
```

This covers `run::` aliases, template edits and [Python client regressions](http-architecture.md#test-coverage).
It also checks model validation under both Python harness locks. See
[Java interoperability](rust-java.md) for a standalone reproduction.
