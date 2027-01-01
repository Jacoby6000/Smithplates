# Trace a generator change

The [aggregate library](../../rust/generator/src/lib.rs) coordinates the
[linked generators](architecture.md#provider-boundaries). Its
[CLI](../../rust/generator/src/main.rs) connects composition, inspection
and OpenAPI to the [shared CLI](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/cli.rs)
for argument handling, stdin and staged writes. Neither entry point
assembles Smithy IDL. Start with the [host projection](rust-traits.md)
if a trait or member is already missing from the input.

## Stage boundaries

Follow a projected Smithy 2.0 JSON AST and the **unwrapped** language settings
through these stages. `Diagnostic.stage` distinguishes `settings`, `model`,
`generation`, `inspection` and sink `output` errors.

| Decision | Source | What to preserve |
| --- | --- | --- |
| Is the configuration valid? | [`Generator::new`](../../rust/generator/src/lib.rs), [settings adapter](../../rust/generator/src/settings.rs), [HTTP](https://github.com/Smithplates/smithplates-http-core/blob/main/src/settings.rs) and [SQL](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/settings.rs) | Check selectors, dialects and supported combinations. Resolve Python telemetry per signal and target before planning. |
| What shapes does the host supply? | [Trait hooks](../../rust/generator/src/model.rs), [`prepare_with`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/model.rs) | Resolve effective mixins, check traits, supply missing prelude types and use `Unit` for omitted operation sides. Preserve member order. |
| Is the feature contract valid? | [SQL extraction and DDL](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/planner.rs), [HTTP validation](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate.rs) | Discover nested resource operations. Check the schema or service before narrowing output. Generate schema and forward migrations independently of service pages. |
| Which types are needed? | [Aggregate planner](../../rust/generator/src/planner.rs), [neutral model](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral.rs) | Select services and operations per entry, then follow references. Keep resolution-only aliases distinct from emitted models. Preserve effective applied traits and exact numeric values. |
| Which files belong to this entry? | [Deck](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/deck.rs), [strategy](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/strategy.rs), [`Plan::jobs`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/planner.rs) | Resolve variants, overrides, target ownership, groups and names before rendering. Check destinations after substitution. |
| What goes into each file? | [Typed pages](template-authoring.md#layout), [external interpreter](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/external.rs) | A `View` keeps the full projection alongside the selected IDs, subject or tag. [JPA](https://github.com/Smithplates/smithplates-jpa-java/blob/main/src/jpa.rs) uses a table context instead. |

The CLI passes ownership of the projection to `generate_owned` or `inspect_owned`.
The borrowed methods share the projection when it needs no changes. Both paths
validate shapes in input order and resolve all mixins before applying changes.

For a wrong value, compare the projection with the [planned view](../usage/rust-inspect.md).
`Generator::inspect` returns matching template contexts without evaluating
the templates. It does not verify the resulting code or describe copied
assets, schema SQL or Java entity jobs. `--openapi` follows a
[separate transform](rust-openapi.md), not this renderer path.

## Calling the Rust core crates directly

For standard generation, use the aggregate `smithplates::Generator` or a
provider's `generate(model, settings, root)`. See [Connect your host](../usage/rust-embedding.md#connect-your-host)
for the differences between aggregate and core `Strategy` and `View` types.

When calling `smithplates-codegen-core` directly:

- Pass `&[Feature]` and `&LanguageRules` to `settings::normalize_with`.
  If callbacks need provider state, use `settings::normalize_with_context`
  with `&mut context` as the fourth argument.
- Call `Strategy::configured(language, bundled, external, sections, root)`.
  Set `bundled` to `true` for a built-in `base_config.json`. Take
  `external` from `enableExternalTemplates`. Pass the relevant
  `http.server`, `http.client` or `sql` sections as `&[&Value]`.
- Pass the artifact's role as the last argument to `Plan::view`.

In `smithplates-sql-core`, use `settings::normalize_for::<B>(settings)` for
one backend or `settings::normalize_with_policy(settings, policy)` for a
combined policy. Pass the same `Capabilities::for_backend::<B>()` value to
`Schema::extract_with_capabilities` and `Schema::render`. Rendering passes
it to `deck::compose`; supply it there too if you compose decks directly.

If loading a migration baseline or extracting its schema fails, Python
capabilities preserve the `python.sql.migrationDiff` prefix. The generic
`Schema::extract` reports `sql.migrationDiff` for those failures.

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

For each existing target, save the projection and unwrapped settings
from a known-good build. Run them through that executable, the
[single-target executable](../usage/rust-run.md#run-one-generator),
aggregate CLI and library. Compare relative paths, **unformatted bytes**,
ordered warnings, diagnostic stages and messages before checking formatted
goldens. For a rejection, check both a new destination and an existing
tree: no partial files and no changes to earlier output. Exercise mixed
SQL/HTTP, Java and Python sharing DDL, and provider path conflicts in the
aggregate, not as separate invocations.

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
