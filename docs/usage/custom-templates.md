# Custom templates

Generate a README alongside your SQLite repository with the
[prebuilt CLI preview](rust-install.md). You'll edit two files:

- **Deck** (`outputs.json`): choose which files to create, where to put
  them and which Smithy shapes to use for each file.
- **Template** (`readme.askama`): write the text of each file. Insert
  values from the **view**, the typed data Smithplates supplies for that
  file. The deck's `binding` determines what's in the view.

Smithplates checks the template each time you generate. You can edit it
without installing Rust or rebuilding the CLI. For the HTTP project, try
[adding a Python module](rust-custom-templates.md#add-a-file) instead.
For Scala 0.12.1 templates, [port the SSP source](rust-inspect.md#try-a-structure-override).

## Tutorial: append a custom artifact

Start in the [SQL quickstart](getting-started.md#sql-quickstart) project
with the CLI preview. Keep `model/db.smithy`, `smithy-build.json`, `traits/`
and `tools/smithplates`. Run every command beside `smithy-build.json`.

### 1. Create a small template tree

```sh
mkdir -p my-templates/sql
```

Save `my-templates/sql/readme.askama`:

```markdown
# {{ service.name }}

Repository: `{{ service.id }}`

{% for op in operations %}- `{{ function(op.name) }}`
{% endfor %}
```

`service.name` prints `WidgetRepository`. `service.id` includes its Smithy
namespace. The loop visits each operation, and `function(op.name)` converts
`CreateWidget` to the Python method name `create_widget`.

### 2. Declare the deck

Save `my-templates/sql/outputs.json`:

```json
{
  "shared": [
    {
      "id": "consumer.sql.extra_readme",
      "artifactKind": "src",
      "template": "readme.askama",
      "outputPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}_README.md",
      "binding": { "type": "service" }
    }
  ]
}
```

`shared` includes this output for every dialect. The `service` binding and
`{{serviceModuleName}}` in the path give each repository its own file.
The [path placeholders](#output-path-placeholders) expand to
`example/db/widget_repository_README.md`. `src` puts it under the
`sourceOutputDir` you configure next.

### 3. Point the language SQL block at it

Replace `settings.json` with this file. `enableExternalTemplates` allows
Python generation to read local files. `additionalTemplatesDirectory`
adds your deck to the [bundled SQL deck](../../templates/python/src/db/outputs.json).

```json
{
  "python": {
    "enableExternalTemplates": true,
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "additionalTemplatesDirectory": "my-templates/sql",
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

Run the same build as before:

```sh
smithy build --projection source --plugin smithplates
```

Check for both the new README and the SQLite implementation:

```text
build/smithy/source/smithplates/src/generated/example/db/widget_repository_README.md
build/smithy/source/smithplates/src/generated/example/db/sqlite/widget_repository_aiosqlite.py
```

### 4. Check your first edit

```sh
cat build/smithy/source/smithplates/src/generated/example/db/widget_repository_README.md
```

Expect `example.db#WidgetRepository` and four methods: `create_widget`,
`get_widget`, `update_widget` and `delete_widget`.

Change the first line of `readme.askama` to
`# {{ service.name }} ({{ operations.len() }} methods)`. Repeat the build
and `cat` commands. The heading should read `# WidgetRepository (4 methods)`.
To find more fields, [inspect this README's view](rust-inspect.md).

## Choose what to customize

| Goal | Setting |
| --- | --- |
| Add files while keeping bundled output | `additionalTemplatesDirectory` as above |
| Replace one output | Add an [`overrides` entry](#overrides) in the additional deck |
| Supply the entire output list for a target | `templateDirectory` with a complete deck and its sources |
| Edit the text of bundled Python, TypeScript or Rust files while keeping the output list | [Edit renderer sources](rust-custom-templates.md#edit-renderer-sources) with `templateSourcesDirectory` |

Set `enableExternalTemplates: true` on each language that reads local
files. Put the deck directory on `sql`, `http.server` or `http.client`.
Put `templateSourcesDirectory` on the language itself. Relative settings
paths start at `SMITHY_ROOT_DIR`, or the working directory when unset.
Ship your decks, templates, includes and static files together. Use trusted
sources and review the generated code before running it.

### SQL templates

The bundled Python SQL deck always includes models, service protocols
and the pytest bootstrap for selected repositories. Enabling `sqlite`
or `postgres` adds the corresponding implementation, migration and
transaction helpers and tests. PostgreSQL also includes testcontainers
stubs. Smithplates generates the migration SQL separately.

### SQL enum side path

With the default Python SQL deck, Smithplates writes `enum` and `intEnum`
modules separately. If you replace the whole deck, include any enum files
your code imports. The model filter `{"kind":"enum"}` matches both kinds.

### HTTP templates

The first bundled HTTP side for each output entry also brings in the
model deck. Smithplates checks the server before the client. If you
replace both sides, or the only side you use, supply the models yourself.
See the [Python](../../templates/python/src/http/),
[TypeScript](../../templates/typescript/src/http/) and
[Rust](../../templates/rust/src/http/) decks for IDs and bindings.
Check [override restrictions](rust-custom-templates.md#override-or-replace)
before changing authenticated or signed operations.

## Output deck (`outputs.json`)

Place one `outputs.json` at the root of each deck directory. Use the
[tutorial deck](#2-declare-the-deck) as a starting point. Unknown keys
in the deck, an output or a binding fail validation.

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
Bundled `.ssp` names identify built-in renderers; external `.ssp` templates
require [migration](rust-inspect.md). Other extensions copy verbatim.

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
for example `python.sql.db.service_protocol`. Keep the old binding and
path when other files import that module. See the [override deck](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json)
and [protocol source](../../rust/generator/templates/external/sql-additional-templates-override/service_protocol.askama).

Smithplates rejects duplicate IDs, unknown targets, multiple overrides
of the same ID and cycles, including self-overrides. The replacement
inherits the original HTTP target for output selection.

Two entries in one plan can't write the same path. Across separate plans,
identical files at the same path count once. Different bytes or a file
and directory at the same path fail generation.

### Validation & strictness

- `missing codegen output deck`: check the configured directory and the
  spelling of `outputs.json`. Check that each active source exists under
  that directory.
- `unknown deck variant`: check the selected library, framework or dialect
  against the **primary** deck's keys.
- `unresolved path placeholder`: check the binding and grouping against
  the [token table](#output-path-placeholders).
- For expression and include errors, [read the type diagnostic](rust-custom-templates.md#diagnosing-errors)
  and [inspect the planned output](rust-inspect.md).
