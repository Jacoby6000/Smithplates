# Output deck reference

A deck selects files and their inputs. For a working example, start with
[Custom templates](custom-templates.md). For expressions inside a file,
see the [template language reference](rust-custom-templates.md).

## Choose what to customize

| Goal | Setting |
| --- | --- |
| Add files while keeping bundled output | `additionalTemplatesDirectory` |
| Replace one output | Add an [`overrides` entry](#overrides) in the additional deck |
| Supply the entire output list for a target | `templateDirectory` with a complete deck and its sources. A new language needs the same [`base_config.json`](../../templates/rust/base_config.json) in each replacement directory for naming and types. |
| Edit the text of bundled Python, TypeScript or Rust files while keeping the output list | [Edit renderer sources](rust-custom-templates.md#edit-renderer-sources) with `templateSourcesDirectory` |

Set `enableExternalTemplates: true` on each language that reads trusted
local files. Put [deck settings](configuration.md#custom-codegen-outputs)
on `sql`, `http.server` or `http.client`, and `templateSourcesDirectory`
on the language itself. Relative paths start at `SMITHY_ROOT_DIR` or,
if unset, the working directory. Ship templates, includes and static
files with the deck. Review generated code before running it.

### SQL templates

The [Python SQL deck](../../templates/python/src/db/outputs.json) groups
models, protocols and the pytest bootstrap under `shared`. The `sqlite`
and `postgres` variants add implementations, migration and transaction
helpers and tests. PostgreSQL also includes Testcontainers stubs.
Migration SQL is generated separately. The [Java entity](java-jpa.md)
uses a table view and can't be overridden by a service template.

### SQL enum side path

With the default Python SQL deck, Smithplates writes `enum` and `intEnum`
modules separately. If you replace the whole deck, include any enum files
your code imports. The model filter `{"kind":"enum"}` matches both kinds.

### HTTP templates

For each output entry, the first bundled HTTP side supplies the model
deck (server before client). [Rust request bindings and ureq](rust-http-client.md#get-payloads)
skip the model deck: their input types live in `bindings.rs`. If you
replace both sides, or the only side you use, supply the models yourself.
See the [Python](../../templates/python/src/http/),
[TypeScript](../../templates/typescript/src/http/) and
[Rust](../../templates/rust/src/http/) decks for IDs and bindings.

Keep the bundled implementation for [authenticated](http-plugin.md#authentication)
or [signed](http/authentication.md#signed-request-payloads) operations. Smithplates
rejects HTTP replacements and overrides that bypass it.
[Renderer source edits](rust-custom-templates.md#renderer-source-limits)
also have restrictions.

## Output deck (`outputs.json`)

Place one `outputs.json` at the root of each deck directory. Use the
[tutorial deck](custom-templates.md#2-declare-the-deck) as a starting
point. Unknown keys in the deck, an output or a binding fail validation.

### Top-level shape

| Key | Meaning |
| --- | --- |
| `shared` | Array of outputs added first. Defaults to `[]`. |
| `variants` | Map from variant name to an array of outputs. Defaults to `{}`. |
| `defaultVariant` | Optional HTTP fallback. Must name a key in `variants`. |

SQL adds the enabled variants in order: `sqlite`, then `postgres`. HTTP
uses the selected `webFramework` or `httpLibrary`, for example `fastapi`,
`httpx`, `httpx2`, `fetch` or `axios`. If no value resolves, Smithplates
uses the deck default or its only variant. Multiple remaining choices fail.
Client `mode` selects the library key for `async`, the key with `.sync`
appended for `sync`, or both in that order for `both`.
The [Rust client deck](../../templates/rust/src/http/client/outputs.json)
defaults to `reqwest`. A replacement deck can append
`classpath:rust/src/http/client` to include the shared `mod.rs` and `runtime.rs`.
The [GET deck](../../templates/rust/src/http/client/get.json) supplies
`ureq.sync` for blocking ureq and `bindings` for `bindingsOnly: true`.
Select these through the [client fields](configuration.md#http-settings).
A matching name in a replacement deck alone leaves the shared reqwest
files in place. Selecting only the bundled client runtime still checks
the service against that transport. A custom `rust.http.client` override
selected alone can handle its own wire bindings and document responses.
A models-only output checks the names of selected Rust models and the
types their fields reference, including types from other namespaces.
Repeated tags cannot emit the same Rust definition twice in a file.
Bundled Rust client pages check all model types used by their operations,
even when a host groups the pages by model. Copied model helpers validate
their matching definitions; alias-filtered copies add no model roots.

A primary deck with variants must define every selected key. An additional
deck can define just the variants it extends.

### Output objects

Give each output a unique, nonempty `id` and an `artifactKind`: `src`
selects `sourceOutputDir`, `test` selects `testOutputDir`. You can also
set [`overrides`](#overrides). Choose one set of remaining keys:

| `type` | Required keys | Behavior |
| --- | --- | --- |
| `template` (default) | `template`, `outputPath`, `binding` | Read the named source for each binding match. |
| `static` | `filePath`, `copyToPath` | Copy bytes, including binary data, with an implicit `service` binding. Omit `binding`. |

Source paths start in the deck directory. External `.askama`, `.j2` and
`.txt` templates use the [checked language](rust-custom-templates.md#expressions-and-control-flow).
Bundled `.ssp` names identify built-in renderers, not external template
sources. For an [external override](rust-inspect.md#try-a-structure-override),
use `.askama`, `.j2` or `.txt`. Other supported extensions copy verbatim.

**Fragment:** To copy `notice.txt` literally, including any `{{ ... }}`,
put it beside `outputs.json` and add this object to `shared`:

```json
{
  "id": "consumer.notice",
  "artifactKind": "src",
  "type": "static",
  "filePath": "notice.txt",
  "copyToPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}_notice.txt"
}
```

### Bindings

`binding.type` determines how many files an entry produces:

| Type | Files per output configuration and role |
| --- | --- |
| `once` | One. The view uses the first service by simple name in alphabetical order. |
| `service` | One per service namespace. Include a service placeholder in the path for one per service. |
| `operation` | One per matching operation or group within each service. |
| `model` | One per matching model or group across the selected services. |

Only `model` and `operation` accept these optional keys:

- `filters`: every filter in the array must match. An empty array matches
  everything. Use `"all"`, `"tagged"` or `"untagged"`. For models, use
  `{"kind":"structure"}`, `{"kind":"union"}`, `{"kind":"enum"}` or
  `{"kind":"alias"}`. Request aliases explicitly to select them.
- `groupBy`: `none` (default) gives each match its own file. `all` puts
  all matches into one nonempty group. `tag` groups by the first tag on
  each operation or every tag on each model, skipping untagged shapes.
  Loop over `operations` or `models` in grouped templates.

**Fragment:** For one file per route group, set this `binding` in an HTTP
output object and include `{{serviceModuleName}}` and `{{tagName}}` in
its `outputPath`:

```json
{ "type": "operation", "filters": ["tagged"], "groupBy": "tag" }
```

### Output path placeholders

Use `{{token}}` in `outputPath` and `copyToPath`, for example
`{{smithyNamespaceDir}}/{{modelFileName}}`. These paths accept only
the placeholders below. Write expressions such as `{{ service.name }}`
inside the template.

| Available for | Tokens |
| --- | --- |
| All bindings | `rootNamespaceDir` |
| One namespace | `smithyNamespaceDir`, `packageName`; also `modelNamespace` for `model` and `once` |
| Service, operation and static outputs | `serviceName`, `serviceClassName`, `serviceFileName`, `serviceModuleName`, `serviceNamespace`, `serviceShapeId`, `serviceVersion` |
| Single model | `modelName`, `modelClassName`, `modelFileName`, `modelShapeId` |
| Single operation | `operationName`, `operationClassName`, `operationFileName`, `operationNamespace`, `operationShapeId` |
| `groupBy: "tag"` | `tagName` |

Directory tokens turn `example.db` into `example/db`. An empty root
removes `{{rootNamespaceDir}}/`. Service and operation outputs use the
service namespace. Omit namespace tokens when a model group or `once`
spans namespaces. File names include configured suffixes such as `.py`.

Use relative paths with `/` separators. Empty components, `.`, `..`,
backslashes, colons, NULs and unresolved placeholders fail. The output
directory itself can be `.`.

### Overrides

Give the new entry its own `id`. Set `overrides` to the existing ID,
for example `python.sql.db.service_protocol`. Preserve the binding, path
and imported symbols when other files depend on that module. See the
[SQL override deck](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json)
and [protocol source](../../rust/generator/templates/external/sql-additional-templates-override/service_protocol.askama),
or [override an HTTP structure](rust-inspect.md#try-a-structure-override).

Smithplates rejects duplicate IDs, unknown targets, multiple overrides
of the same ID and cycles, including self-overrides. The replacement
inherits the original HTTP target for output selection.

Two entries in one plan can't write the same path. Across separate plans,
identical files at the same path count once. Different bytes or a file
and directory at the same path fail generation.

### Validation errors

- `missing codegen output deck`: check the configured directory and the
  spelling of `outputs.json`. Check that each active source exists under
  that directory.
- `unknown deck variant`: check the selected library, framework or dialect
  against the **primary** deck's keys.
- `unresolved path placeholder`: check the binding and grouping against
  the [token table](#output-path-placeholders).
- For expression and include errors, [read the type diagnostic](rust-custom-templates.md#diagnosing-errors)
  and [inspect the planned output](rust-inspect.md).
