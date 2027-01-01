# Change a bundled template

Start with a generated path and a fixture that produces it. A missing file
usually calls for a deck or selection change. For wrong content, find the
renderer or copied asset. To customize a single project without rebuilding
Smithplates, use [external templates](../usage/rust-custom-templates.md).

## Layout

Edit the [owning repository](architecture.md#provider-boundaries) first.
The aggregate keeps copies for inspection, template edits, compatibility
checks and packaging. A mirror edit alone doesn't change a linked renderer.

| Source | Aggregate checkout |
| --- | --- |
| Codegen core [base configurations](https://github.com/Smithplates/smithplates-codegen-core/tree/main/config) | `templates/<language>/base_config.json` |
| HTTP Python [`http/telemetry`](https://github.com/Smithplates/smithplates-http-python/tree/main/resources/python/src/http/telemetry) | `templates/python/src/http/telemetry/` |
| SQL Python [`db/telemetry`](https://github.com/Smithplates/smithplates-sql-python/tree/main/resources/python/src/db/telemetry) | `templates/python/src/db/telemetry/` |
| Language provider `resources/<language>/src/` decks and verbatim assets | [`templates/<language>/src/`](../../templates/) |
| Language provider `templates/<group>/` pages and includes | [`rust/generator/templates/<group>/`](../../rust/generator/templates/) |
| [ureq runtime](https://github.com/Smithplates/smithplates-http-rust/blob/main/crates/ureq/src/runtime.rs) | `templates/rust/src/http/client/ureq/runtime.rs` |
| Golden inputs, expected output and [external fixture decks](../../rust/generator/templates/external/) | Maintained here for aggregate comparisons, not bundled renderer sources |

Trace names and types to [strategy.rs](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/strategy.rs),
overrides to [deck.rs](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/deck.rs)
and job expansion to [planner.rs](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/planner.rs).

For example, find `client.rs` in the `reqwest` variant of the
[Rust client deck](https://github.com/Smithplates/smithplates-http-rust/blob/main/resources/rust/src/http/client/outputs.json).
Its `client.ssp` is a stable dispatch key, **not** a source file. Follow
the [reqwest renderer](https://github.com/Smithplates/smithplates-http-rust/blob/main/crates/reqwest/src/lib.rs)
to [client.rs.askama](https://github.com/Smithplates/smithplates-http-rust/blob/main/templates/reqwest/client.rs.askama).
In the same deck `runtime.rs` names a [verbatim asset](https://github.com/Smithplates/smithplates-http-rust/blob/main/resources/rust/src/http/client/runtime.rs).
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

Providers embed resources with the [shared build helper](https://github.com/Smithplates/smithplates-codegen-core/blob/main/assets/src/lib.rs).
Askama compiles bundled pages against typed views. The [aggregate planner](../../rust/generator/src/planner.rs)
gets runtime assets from the linked crates, not from the mirrors.

From `rust/`, run `cargo test --locked -p smithplates --lib editable_resources_match_the_linked_providers`.
This compares each mirrored config, deck, runtime file and page with the
linked bytes. To catch missing copies too, [check the package inventory](rust-distribution.md#update-provider-pins).

External decks use a checked subset of Askama for `.askama`, `.j2` and
`.txt` files, not executable SSP. Keep [ported fixture decks](../../rust/generator/templates/external/)
separate from bundled assets.

When editing a Python, TypeScript or Rust page, keep
[`templateSourcesDirectory`](../usage/rust-custom-templates.md#edit-renderer-sources)
working:

- Pass the same view and `#[template]` path to `programs.page`. Declare
  fields and methods for nested views with `expose!`. The
  [interpreter](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/external/record.rs) needs types even
  for absent options and empty lists. Check includes and unvisited branches.
- Resolve page includes relative to the root of `templates/` in the provider. Use
  `programs.verbatim` for plain page helpers. Apply the same formatting
  after either render path.
- Keep [protected HTTP pages and includes](../../rust/generator/tests/protected.rs)
  identical to the linked bytes, even when requested by a SQL deck.
  Check [cross-feature and cache cases](../../rust/generator/tests/embedding.rs).

## SQL templates

The [Python deck](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/outputs.json) shares models
and repository protocols. Dialect variants add drivers, transaction helpers
and generated tests. The [migration engine](https://github.com/Smithplates/smithplates-sql-python/blob/main/resources/python/src/db/migrations/outputs.json)
has its own deck. Schema SQL and standalone Python enum files follow
[separate paths](sql-architecture.md).

The [Java deck](https://github.com/Smithplates/smithplates-jpa-java/blob/main/resources/java/src/db/outputs.json)
binds `entity.ssp` to physical tables. Edit [jpa.rs](https://github.com/Smithplates/smithplates-jpa-java/blob/main/src/jpa.rs)
and [entity.java.askama](https://github.com/Smithplates/smithplates-jpa-java/blob/main/templates/jpa/entity.java.askama).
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

1. Check the [pinned manifest](../../scripts/parity/v0.12.1.sha256).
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

Test the provider first, then [update its pin and mirrors](rust-distribution.md#update-provider-pins).
Run `./validate --target generator` in the aggregate.
Compare the affected fixture, [check both render paths](rust-generator.md#host-checks),
then [execute the generated code](integration-tests.md).
For template performance changes, use the [paired benchmark](rust-benchmark.md).

## Adding a new bundled language or framework

Define its supported settings and rejection cases first. Add the strategy,
deck, renderer and assets in the owning crates. Check provider resource
lookups, aggregate dispatch and the [package inventory](rust-distribution.md#update-provider-pins).
Wire fixtures into
[projection](../../scripts/parity/project.sh), [comparison](../../scripts/parity/compare.sh)
and the [harness runner](../../scripts/parity/run-harnesses.sh).
Verify the new target appears in validation and CI. Update the
[support matrix](../usage/support.md), configuration and examples.
