# `outputs.json` contract

[Codegen core](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/deck.rs)
decodes decks, expands variants and resolves overrides.
[HTTP](https://github.com/Smithplates/smithplates-http-core/blob/main/src/deck.rs)
and [SQL](https://github.com/Smithplates/smithplates-sql-core/blob/main/src/deck.rs)
compose their own decks.
[`planner.rs`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/planner.rs) expands bindings and resolves
paths. The [providers](module-layout.md#where-to-change-generation) render the jobs.
For working examples, see the [Python DB deck](../templates/python/src/db/outputs.json),
[TypeScript client](../templates/typescript/src/http/client/outputs.json),
[grouped Rust models](../templates/rust/src/http/models/outputs.json) and
[external structure override](../rust/generator/templates/external/http-additional-templates-override/outputs.json).

## Loading and composition

Each [configured target](plugin-consumer-config.md) loads `outputs.json` from
its template directory. Bundled defaults are `classpath:<language>/src/db`
and `classpath:<language>/src/http/{server,client}`. A filesystem replacement
supplies its own deck. Unknown fields on decks, outputs and bindings fail
decoding.

| Top-level key | Meaning |
| --- | --- |
| `shared` | Output array, default `[]`. Expanded before variants. |
| `variants` | Map from key to output array, default `{}`. |
| `defaultVariant` | Optional key that must exist in `variants`. |

- SQL selects enabled dialects in `sqlite`, `postgres` order. HTTP uses
  `webFramework` or `httpLibrary` after settings normalization, then the
  deck default or a sole variant. Multiple unresolved choices fail.
  Client `mode` selects `<key>` for async, `<key>.sync` for sync, or both
  in that order. Rust defaults to `reqwest`. The bundled
  [GET deck](../templates/rust/src/http/client/get.json) selects `ureq.sync`
  for blocking ureq or `bindings` for `bindingsOnly: true`. The public
  client classpath retains the shared reqwest runtime for other decks,
  including a replacement that uses either key as its own variant name.
- Per HTTP output entry, the first bundled side (server before client)
  also loads `http/models`, except for Rust bindings and ureq.
  A filesystem side does not consume this slot.
  Next comes `additionalTemplatesDirectory`, then the active provider
  telemetry deck ([HTTP](../templates/python/src/http/telemetry/outputs.json)
  or [SQL](../templates/python/src/db/telemetry/outputs.json)).
  Model and additional decks use the main deck's keys and skip missing
  variants. A main deck with variants must define each requested key.
- SQL migration DDL and the default Python DB deck's standalone string and
  integer enum files are generated separately. See [SQL planning](../docs/contributing/sql-architecture.md#neutral-extraction-and-planning).

## Output fields and sources

Every output requires a nonblank `id` and `artifactKind` (`src` for
`sourceOutputDir`, `test` for `testOutputDir`). `overrides` is optional.
Choose exactly one set of fields:

| `type` | Required fields | Behavior |
| --- | --- | --- |
| `template` (default) | `template`, `outputPath`, `binding` | The source directory and extension determine rendering or copying. |
| `static` | `filePath`, `copyToPath` | Copy bytes, including binary files, with an implicit `service` binding. Omit `binding`. |

Source paths are relative to the deck directory. For a bundled HTTP models
deck, `models/` in the resource name refers to the existing models directory.

- Bundled `.ssp` names select Rust renderers. Other bundled sources copy
  verbatim. See [resource packaging](module-layout.md#template-sources-and-packaging).
- Filesystem `.askama`, `.j2` and `.txt` templates use the [checked Askama
  subset](../docs/usage/rust-custom-templates.md). External `.ssp` templates
  fail. Other extensions copy verbatim. Use `static` to copy a `.txt` file
  unchanged, or a `template` with a verbatim extension for a custom binding.

## Bindings

`binding.type` is required. Expansion runs per output entry and role with
selected services. Only `operation` and `model` support grouping and filters.

| Type | Expansion |
| --- | --- |
| `once` | One job for this plan. The service context uses the smallest simple service name. |
| `service` | One job per service namespace unless the path contains `{{service`, which selects every service. Use `{{serviceModuleName}}` to separate services. |
| `operation` | Expand each selected service's operations independently. |
| `model` | Expand the entry's reachable models once across services. An explicit alias filter switches the input to aliases from the neutral system. |

`filters` defaults to `[]`. Every filter must match: `"all"`, `"tagged"`,
`"untagged"` or, for models, `{"kind":"structure"}` with kind `structure`,
`union`, `enum` (includes `intEnum`) or `alias`.

`groupBy` defaults to `none` (one subject per match). `all` collects matches
in a single nonempty group. `tag` creates a group per distinct tag, skipping
untagged shapes. [`model::tags`](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/model.rs) uses only the
first operation tag and all model tags. Groups narrow the corresponding
list in the [renderer view](codegen-core.md#renderer-view). A bundled HTTP
renderer can return `false` from `Renderer::uses_model_group` to keep all
model references for a client page. The group still selects the path and tag.
Verbatim copies bound to models validate each matching subject or group;
alias-filtered copies validate the service without adding model roots.

## Destination placeholders

`outputPath` and `copyToPath` use literal `{{token}}` substitutions.
These differ from expressions inside Askama sources.

| Available for | Tokens |
| --- | --- |
| All bindings | `rootNamespaceDir` |
| One namespace | `smithyNamespaceDir`, `packageName`; also `modelNamespace` for `model` and `once` |
| `service` and `operation`, including operation groups | `serviceName`, `serviceClassName`, `serviceFileName`, `serviceModuleName`, `serviceNamespace`, `serviceShapeId`, `serviceVersion` |
| Single model | `modelName`, `modelClassName`, `modelFileName`, `modelShapeId` |
| Single operation | `operationName`, `operationClassName`, `operationFileName`, `operationNamespace`, `operationShapeId` |
| `groupBy: "tag"` | `tagName` |

Namespace tokens use the service namespace for operation and service jobs.
Model groups must agree on the model namespace, and `once` must agree across
selected services, to use namespace tokens. Directory tokens replace dots
with `/`; an empty root removes `{{rootNamespaceDir}}/`. `serviceModuleName`
and `tagName` use member naming. File names include configured suffixes,
such as `.py` in [Python](../templates/python/base_config.json).

Unresolved delimiters fail. Use relative `/`-separated paths without empty,
`.` or `..` components, backslashes, colons or NULs. The output base itself
may be `.`.

## Overrides, selection and collisions

1. Give replacements a new ID and set `overrides` to the existing ID.
   Within the composed set, duplicate IDs, multiple replacements for one
   ID, unknown targets and cycles (including self-overrides) fail.
2. The surviving replacement inherits the original output's HTTP target
   for selection. `once` belongs to `runtime`; model bindings and other
   `models/` sources belong to `models`; remaining outputs use their role.
   Python `namespacePackages` suppresses `python.http.models.init` through
   override chains.
3. Duplicate destinations within a plan fail before rendering, even for
   identical bytes. Across plans, `Generation::insert` accepts identical bytes
   once and rejects differing content or file/directory conflicts. See
   [split-output tests](../rust/generator/tests/split.rs).
