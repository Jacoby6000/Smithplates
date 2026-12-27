# Codegen core

The shared types and planner live in the `smithplates` crate. See the
[workspace map](module-layout.md) for renderer ownership and the
[embedding guide](../docs/usage/rust-embedding.md) for the public API.

## From projection to selection

1. [`Generator::new`](../rust/generator/src/lib.rs) normalizes
   [language settings](plugin-consumer-config.md) and stores the project root.
   `generate` and `inspect` both normalize the projected Smithy 2.0 JSON AST.
2. [`model::normalize`](../rust/generator/src/model.rs) expands retained
   mixins, checks trait values, supplies missing prelude types and fills
   absent operation input/output slots with `smithy.api#Unit`.
   `services` follows nested resources, collection and lifecycle operations.
   HTTP operations require `@http` and a route tag.
3. [`planner::generate`](../rust/generator/src/planner.rs) loads a `Strategy`
   per language. Before selecting entries, it runs `sql_ir::extract` and
   `ddl::migrations` for SQL or `http_validate::validate` for each HTTP service.
4. For each entry, `model::select` filters services and operations.
   `model::reachable` follows input, output and error references, including
   service errors, members and collections. SQL also starts from all tables.
   The emission list contains structures, unions and both enum kinds,
   excluding `Unit` and the SQL `DerivedStruct` marker.
5. `neutral::lower` validates that selection. The planner collects alias IDs
   from the resulting system and composes [output decks](codegen-output-deck.md)
   per role. `Plan::run` expands jobs and checks destinations before rendering.

## Neutral types and metadata

[`System<M, S, O>`](../rust/generator/src/neutral.rs) contains a `ModelSet`
indexed by absolute `ModelId`, selected IDs and `ServiceModel` values with
their operations. Keep three lookups distinct:

- `selected_models()` iterates models chosen for emission.
- `models` includes resolution-only definitions. `resolve` looks up an ID;
  `underlying` follows outer aliases until a container or non-alias type.
- `used_types()` deduplicates direct references in first-use order. It walks
  contained types, including map keys before values, and stops at named
  references. Service usage combines operation usage; service-level errors
  are stored separately.

[`NeutralType`](../rust/generator/src/neutral/types.rs) covers scalars,
timestamps, lists, maps, optionals and model references. `optional()` collapses
nested wrappers. Member timestamp formats take precedence over target formats.
Sparse collections wrap elements or map values in `Optional`. Operation `Unit`
slots lower to `None`.

[`Metadata<F>`](../rust/generator/src/neutral/traits.rs) holds documentation,
tags, applied traits and feature data. Services, operations, models, fields,
union variants and enum values retain trait values as recursive `SmithyNodeValue`
nodes. Numbers preserve decimal text. An implicit string enum value gets a
synthetic `smithy.api#enumValue`. Keep consumer-specific interpretation in
[external templates](../docs/usage/rust-custom-templates.md#helpers).

[`lower_with`](../rust/generator/src/neutral/lower.rs) lets callers enrich
successfully lowered entities and add errors before [system validation](../rust/generator/src/neutral/validate.rs).
Diagnostics cover duplicate IDs, unresolved references and alias cycles;
they are sorted and deduplicated. Named recursive structures can pass this
check. The [reqwest capability checks](../rust/generator/src/reqwest/capabilities.rs)
reject recursion for the bundled Rust client.

## Naming and syntax

[`Strategy`](../rust/generator/src/strategy.rs) reads `base_config.json`.
It applies naming style and suffix, illegal-character remaps and reserved
keyword remaps in order. Packages format each namespace component and use
the configured separator. `render_type` takes a projected shape ID;
`render_neutral` takes a `System` and a lowered type. Type syntax uses
`{inner}`, `{element}`, `{key}`, `{value}` and `{name}` in the respective
optional, list, map and model-reference patterns.

## Renderer view

[`View`](../rust/generator/src/lib.rs) borrows the full normalized projection.
Use `shape(id)` for transitive lookups even when a group narrows `operations`
or `models`. The view also supplies the service ID, optional `subject` and
`tag`, language settings, output entry, package, strategy, root and artifact
identity (`id`, `role`, `variant`, `template`).

- Bundled renderers build typed Askama contexts from the view. Feature
  renderers can read binding facts directly from projected shapes.
- [`external`](../rust/generator/src/external.rs) checks source expressions
  and includes against its [binding schema](../rust/generator/src/external/schema.rs)
  before interpretation. [`--inspect`](../docs/usage/rust-inspect.md) returns
  matching `types` and `values` contexts without evaluating templates. Include
  the source or test base in the relative path. Copies, DDL and standalone
  SQL enums have no inspectable job.

Generation returns relative paths mapped to bytes plus warnings. `generate_into`
calls the host sink once after success. The host owns atomic publication.
`Diagnostic.stage` distinguishes `settings`, `model`, `generation`, `inspection`
and `output` failures. See [generator tests](../docs/contributing/testing.md#unit-tests).
