# Codegen core

The shared types and planner live in [codegen core](https://github.com/Smithplates/smithplates-codegen-core).
The aggregate `smithplates` crate re-exports neutral types and provides
its own `Strategy` and `View` for embedding compatibility. See the
[workspace map](module-layout.md) for renderer ownership and the
[embedding guide](../docs/usage/rust-embedding.md) for the public API.

## From projection to selection

1. [`Generator::new`](../rust/generator/src/lib.rs) normalizes
   [language settings](plugin-consumer-config.md) and stores the project root.
   `generate` and `inspect` both normalize the projected Smithy 2.0 JSON AST.
2. The [aggregate model adapter](../rust/generator/src/model.rs) supplies
   HTTP and SQL checks to [`model::prepare_with`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/model.rs).
   It expands retained mixins, checks trait values, supplies missing prelude types and fills
   absent operation input/output slots with `smithy.api#Unit`.
   `services` follows nested resources, collection and lifecycle operations.
   HTTP operations require `@http` and a route tag.
3. [`planner::generate`](../rust/generator/src/planner.rs) loads a `Strategy`
   per language. [SQL core](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/planner.rs)
   extracts physical and query schemas and plans migrations.
   [HTTP core](https://github.com/Smithplates/smithplates-http-core/blob/main/src/planner.rs)
   checks each service and passes source protection to SQL before page loading.
4. For each entry, `model::select` filters services and operations.
   `model::reachable` follows input, output and error references, including
   service errors, members and collections. SQL also starts from all tables.
   The emission list contains structures, unions and both enum kinds,
   excluding `Unit` and the SQL `DerivedStruct` marker.
5. `neutral::lower` validates that selection. The planner collects alias IDs
   from the resulting system and composes [output decks](codegen-output-deck.md)
   per role. `Plan::jobs` expands jobs and checks destinations before rendering.

## Neutral types and metadata

[`System<M, S, O>`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral.rs) contains a `ModelSet`
indexed by absolute `ModelId`, selected IDs and `ServiceModel` values with
their operations. Keep three lookups distinct:

- `selected_models()` iterates models chosen for emission.
- `models` includes resolution-only definitions. `resolve` looks up an ID;
  `underlying` follows outer aliases until a container or non-alias type.
- `used_types()` deduplicates direct references in first-use order. It walks
  contained types, including map keys before values, and stops at named
  references. Service usage combines operation usage; service-level errors
  are stored separately.

[`NeutralType`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral/types.rs) covers scalars,
timestamps, lists, maps, optionals and model references. `optional()` collapses
nested wrappers. Member timestamp formats take precedence over target formats.
Sparse collections wrap elements or map values in `Optional`. Operation `Unit`
slots lower to `None`.

[`Metadata<F>`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral/traits.rs) holds documentation,
tags, applied traits and feature data. Services, operations, models, fields,
union variants and enum values retain trait values as recursive `SmithyNodeValue`
nodes. Numbers preserve decimal text. An implicit string enum value gets a
synthetic `smithy.api#enumValue`. Keep consumer-specific interpretation in
[external templates](../docs/usage/rust-custom-templates.md#helpers).

[`lower_with`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral/lower.rs) lets callers enrich
successfully lowered entities and add errors before [system validation](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/neutral/validate.rs).
Diagnostics cover duplicate IDs, unresolved references and alias cycles;
they are sorted and deduplicated. Named recursive structures can pass this
check. The [reqwest capability checks](https://github.com/Smithplates/smithplates-http-rust/blob/main/crates/reqwest/src/capabilities.rs)
reject recursion for the bundled Rust client.

## Naming and syntax

[`Strategy`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/strategy.rs) reads `base_config.json`.
It applies naming style and suffix, illegal-character remaps and reserved
keyword remaps in order. Packages format each namespace component and use
the configured separator. `render_type` takes a projected shape ID;
`render_neutral` takes a `System` and a lowered type. Type syntax uses
`{inner}`, `{element}`, `{key}`, `{value}` and `{name}` in the respective
optional, list, map and model-reference patterns.

## Renderer view

[`View`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/lib.rs) borrows the full normalized projection.
Use `shape(id)` for transitive lookups even when a group narrows `operations`
or `models`. The view also supplies the service ID, optional `subject` and
`tag`, language settings, output entry, package, strategy, root and artifact
identity (`id`, `role`, `variant`, `template`).

- Bundled renderers build typed Askama contexts from the view. Use both
  absolute IDs for [checked HTTP operations](https://github.com/Smithplates/smithplates-http-core/blob/main/docs/operations.md).
  Python SQL adds [`sql_protocol`](https://github.com/Smithplates/smithplates-sql-python/blob/main/src/external.rs)
  to both render and inspection contexts.
- [`external`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/external.rs) checks source expressions
  and includes against its [binding schema](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/external/schema.rs)
  before interpretation. [`--inspect`](../docs/usage/rust-inspect.md) returns
  matching `types` and `values` contexts without evaluating templates. Include
  the source or test base in the relative path. Copies, DDL and standalone
  SQL enums and Java entities have no inspectable job.

Generation returns relative paths mapped to bytes plus warnings. `generate_into`
calls the host sink once after success. The host owns atomic publication.
`Diagnostic.stage` distinguishes `settings`, `model`, `generation`, `inspection`
and `output` failures. See [generator tests](../docs/contributing/testing.md#unit-tests).
