# Change a bundled template

Start with a generated path and a fixture that produces it. A missing file
usually calls for a deck or selection change. For wrong content, find the
renderer or copied asset. To customize a single project without rebuilding
Smithplates, use [external templates](../usage/rust-custom-templates.md).

## Layout

| Decision | Source |
| --- | --- |
| Language naming and type syntax | `templates/<language>/base_config.json` and [strategy.rs](../../rust/generator/src/strategy.rs) |
| Files, paths, bindings and variants | `outputs.json` under the [language's `src/` tree](../../templates/) |
| Which entries survive overrides and filters | [deck.rs](../../rust/generator/src/deck.rs) and [planner.rs](../../rust/generator/src/planner.rs) |
| View fields and render decisions | [Rust renderers](../../rust/generator/src/) |
| Rendered text and includes | [Askama pages](../../rust/generator/templates/) |
| Unchanged runtime files | Assets beside the deck, not the generated copies under `tests/` |

For example, find `client.rs` in the [Rust client deck](../../templates/rust/src/http/client/outputs.json).
Its `client.ssp` is a stable dispatch key, **not** a source file. Follow
`planner::render` to [reqwest.rs](../../rust/generator/src/reqwest.rs), then
edit [client.rs.askama](../../rust/generator/templates/reqwest/client.rs.askama).
In the same deck `runtime.rs` names a [verbatim asset](../../templates/rust/src/http/client/runtime.rs).
Changing the Askama page cannot change that file.

## Add or move an artifact

1. Choose `shared` for every selected variant or the appropriate `variants`
   entry. Give the output a unique `id`. An `overrides` chain replaces an
   existing ID and inherits its target; unknown, repeated or cyclic
   replacements fail.
2. Set `artifactKind` to `src` or `test` for the corresponding output root.
   A template entry needs `template`, `binding` and `outputPath`. A `static`
   entry instead uses `filePath` and `copyToPath`. Bundled template entries
   without an `.ssp` suffix copy bytes but still expand their bindings.
3. Bind to `once`, `service`, `model` or `operation`. Only models and
   operations take filters or `groupBy`. A grouped render receives a list,
   not a single subject. Use `{{tagName}}` for tag groups and
   `{{serviceModuleName}}` for per-service subdirectories. Keep shared models
   outside service directories. A group spanning namespaces cannot supply
   one `{{smithyNamespaceDir}}`.
4. Check the [planned path](../usage/rust-inspect.md) for a rendered job.
   Use relative paths without empty, `.` or `..` segments. Check for
   [collisions](rust-generator.md#publication) with both combined and split
   outputs. Inspection skips copies and does not execute templates.

## Template precompilation

[build.rs](../../rust/generator/build.rs) embeds base configurations, decks
and assets from `templates/` in the checkout or `generator/resources/` in
a source distribution. Askama compiles bundled pages against typed views.
External decks use a checked subset of Askama for `.askama`, `.j2` and
`.txt` files, not executable SSP. Keep [ported fixture decks](../../rust/generator/templates/external/)
separate from bundled assets.

When editing a Python, TypeScript or Rust page, keep
[`templateSourcesDirectory`](../usage/rust-custom-templates.md#edit-renderer-sources)
working:

- Pass the same view and `#[template]` path to `programs.page`. Declare
  fields and methods for nested views with `crate::expose!`. The
  [interpreter](../../rust/generator/src/external/record.rs) needs types even
  for absent options and empty lists. Check includes and unvisited branches.
- Resolve includes relative to `rust/generator/templates`. Use
  `programs.verbatim` for plain page helpers. Apply the same formatting
  after either render path.
- Register new HTTP source groups in `build.rs`. Protected HTTP pages and
  includes must match bundled bytes, even when requested by a SQL deck.
  Check [cache and authentication cases](../../rust/generator/tests/embedding.rs).

## SQL templates

The [Python deck](../../templates/python/src/db/outputs.json) shares models
and repository protocols. Dialect variants add drivers, transaction helpers
and generated tests. The [migration engine](../../templates/python/src/db/migrations/outputs.json)
has its own deck. Schema SQL and standalone Python enum files follow
[separate paths](sql-architecture.md).

The [Java deck](../../templates/java/src/db/outputs.json) binds `entity.ssp`
to physical tables. Edit [jpa.rs](../../rust/generator/src/jpa.rs) and
[entity.java.askama](../../rust/generator/templates/jpa/entity.java.askama).
A service-scoped override cannot replace `java.sql.entity`. Check
[the Java fixture and harness](integration-tests.md#java-entities-only).

## HTTP templates

Use the [HTTP change map](http-architecture.md#change-map) to select a case.
For Python, compare both sync and async clients and keep shared models
usable without FastAPI. For TypeScript, cover fetch and axios plus WebSockets
when changing paths or serialization. For Rust, check [flat model names](rust-http-client.md)
across namespaces.

## Adding or updating a golden case

From the repository root:

1. Check the [pinned manifest](../../scripts/rust-parity/v0.12.1.sha256).
   **Do not overwrite a pinned tree with fresh output.** The audit runs
   before comparison. Use a new fixture for new behavior or document an
   exact [reviewed difference](rust-parity.md#reviewed-output-changes).
2. For a new case, create `templates/<language>/tests/<case>/smithy/` with
   a minimal model. Beside it, add `smithy-build.json` with `sources` set
   to `["smithy"]` and settings under `plugins.smithplates`. Create an
   `expected/` directory for the complete successful tree. See
   [Java entities](../../templates/java/tests/sql-entities/) for an example.
3. Run `./scripts/run-template-golden-tests.sh 'java/sql-entities'`, replacing
   the key with yours. An empty expected tree fails comparison. Inspect
   `output/`, `stderr` and `diff` under the [reported case](testing.md#golden-render-tests).
   A missing file may reflect a selector or a missing binding, not a new
   expectation.
4. For an unpinned case, copy only reviewed output into `expected/`, remove
   obsolete files and stage added or removed paths before comparing again.
   Git supplies the file list. Review the full diff, including generated
   migrations, helpers and tests. The comparison should now report `PASS`.

For a rejection, prefer a Rust test that asserts the diagnostic and absence
of partial output. The comparator recognizes the existing path-collision
case explicitly; a missing `expected/` directory is not a negative test.

## Validation workflow

Run `./validate --target generator` to compile the pages and test the Rust
code. Compare the affected fixture, [check both render paths](rust-generator.md#host-checks),
then [execute the generated code](integration-tests.md).
For template performance changes, use the [paired benchmark](rust-benchmark.md).

## Adding a new bundled language or framework

Define its supported settings and rejection cases first. Add the strategy,
deck, renderer and assets. Check resource discovery in `build.rs` and
[source packaging](rust-distribution.md). Wire fixtures into
[projection](../../scripts/rust-parity/project.sh), [comparison](../../scripts/rust-parity/compare.sh)
and the [harness runner](../../scripts/rust-parity/run-harnesses.sh).
Verify the new target appears in validation and CI. Update the
[support matrix](../usage/support.md), configuration and examples.
