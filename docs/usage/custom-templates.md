# Custom templates

Use an `outputs.json` file (a **deck**) to declare which artifacts the
[Rust generator](rust-run.md) should write. Supply templates in a checked
[subset of Askama](rust-custom-templates.md) or copy static files. Bundled
targets include Python SQL, FastAPI, Python HTTP clients and HTTP clients
for TypeScript and Rust.

For [v0.12.1 templates](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/custom-templates.md),
follow the [migration guide](rust-migration.md) and [inspect each binding](rust-inspect.md)
before porting the source.

There are two consumer extension modes:

| Mode | Setting | Effect |
|------|---------|--------|
| **Append / override** | `additionalTemplatesDirectory` on `sql`, `http.server`, or `http.client` | Consumer deck is appended to the bundled deck; `"overrides": "<bundled-id>"` replaces a bundled output by id |
| **Full replacement** | `templateDirectory` | Replaces the bundled deck entirely; the custom root must ship a complete `outputs.json` |

Set `enableExternalTemplates: true` on each language that reads files from
disk. Relative paths start at `SMITHY_ROOT_DIR` or the working directory
when unset. Use trusted sources and review generated code before running it.
See [Configuration — Custom codegen outputs](configuration.md#custom-codegen-outputs).

## Tutorial: append a custom artifact

Use the Rust preview and the [SQL quickstart](getting-started.md#sql-quickstart).
Keep the model, `traits/`, `tools/` and `smithy-build.json` from the CLI
setup. This walkthrough adds a Markdown file beside the generated repository.

### 1. Create a small template tree

```text
my-templates/sql/
  outputs.json
  readme.askama
```

Save this as `my-templates/sql/readme.askama`:

```markdown
# {{ service.name }}

Repository: `{{ service.id }}`

{% for op in operations %}- `{{ function(op.name) }}`
{% endfor %}
```

### 2. Declare the deck

`my-templates/sql/outputs.json`:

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

Pick an `id` distinct from those in the [bundled SQL deck](../../templates/python/src/db/outputs.json).
The placeholders in `outputPath` follow the [deck rules](#output-path-placeholders).
Inside `readme.askama`, use [template variables](rust-custom-templates.md#variables-and-fields).

### 3. Point the language SQL block at it

Save this as `settings.json`:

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

Run from the project root:

```sh
smithy build --projection source --plugin smithplates
```

Check these two paths. The first file lists the repository operations.
The second is the bundled SQLite implementation.

```text
build/smithy/source/smithplates/src/generated/example/db/widget_repository_README.md
build/smithy/source/smithplates/src/generated/example/db/sqlite/widget_repository_aiosqlite.py
```

Edit the template and rerun the same command to update the Markdown file.

### 4. Override a bundled file (optional)

Set `"overrides": "python.sql.db.service_protocol"` on a new entry with
its own ID. Preserve the original binding and output path so imports keep
working. See the [override deck](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json)
and [protocol template](../../rust/generator/templates/external/sql-additional-templates-override/service_protocol.askama).

### 5. Full deck replacement

Point `templateDirectory` at a directory containing a complete `outputs.json`
and its sources. For a new language, include a `base_config.json` with the
same naming and type rules in every replacement directory. See
[Override or replace](rust-custom-templates.md#override-or-replace).

## Inspect applied Smithy traits

The projected model supplies traits on services, operations, models and
fields. For a custom trait on a service, use its absolute Smithy ID:

```jinja
{% if let Some(value) = service.get_trait("example.codegen#custom") %}
{{ value.json }}
{% endif %}
```

Use `.has_trait(id)` to test presence, or iterate over `service.traits`
to read each trait's `id`, `name`, `namespace` and `value`. See
[helpers](rust-custom-templates.md#helpers) for reading object members and
arrays. Use [`--inspect`](rust-inspect.md) to see the available fields for
a particular output.

## SQL templates

Configure SQL templates per language target:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "sql": {
      "templateDirectory": "custom-templates/python/src/db",
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

Omit `templateDirectory` to use the [bundled SQL deck](../../templates/python/src/db/outputs.json).
It selects the following artifacts:

- Shared: model and protocol templates.
- SQLite-enabled: SQLite service, migration, transaction, and test templates.
- Postgres-enabled: Postgres service, migration, transaction, test, and testcontainers-stub templates.
- With no enabled dialects, only shared entries run, including the pytest bootstrap.

## HTTP templates

Configure HTTP templates under each language's `server` (and/or `client`) settings:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "http": {
      "server": {
        "webFramework": "fastapi",
        "templateDirectory": "custom-templates/python/src/http/server"
      },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

The bundled [Python decks](../../templates/python/src/http/) cover server,
client and models. [TypeScript](../../templates/typescript/src/http/) and
[Rust](../../templates/rust/src/http/) have client and model decks. A
filesystem replacement must supply any model files it needs. Use an
additional deck to keep bundled model generation.

## Output deck (`outputs.json`)

Each configured directory contains an `outputs.json` file. Use bundled
decks as references for IDs, paths and bindings. Supply your own sources
for external entries: bundled renderer identifiers refer to code in the CLI.

### Top-level shape

```jsonc
{
  "shared":   [ /* outputs emitted for every enabled configuration */ ],
  "defaultVariant": "fastapi",          // optional; used when selection is omitted
  "variants": {                       // optional; default {}
    "fastapi": [ /* emitted only when the "fastapi" web framework is enabled */ ],
    "sqlite":  [ /* emitted only when the "sqlite" dialect is enabled */ ]
  }
}
```

- `shared` (optional, default `[]`) — always emitted.
- `defaultVariant` (optional) — variant selected when the consumer omits the corresponding framework or library setting. It must name a key in `variants`.
- `variants` (optional, default `{}`) — keyed by the enabled framework/library/dialect (`fastapi`, `httpx`, `httpx2`, `fetch`, `axios`, `sqlite`, `postgres`, …). The emitted set is `shared` plus every enabled variant.

### Output objects

Each output has common keys plus type-specific keys.

| key            | required | notes |
|----------------|----------|-------|
| `id`           | yes      | Stable, unique id, e.g. `python.http.server.app_factory`. |
| `artifactKind` | yes      | `"src"` or `"test"` — selects the source vs test output root. |
| `type`         | no       | `"template"` (default) or `"static"`. |
| `overrides`    | no       | `id` of another output this one replaces. |

**`type: "template"`** (rendered, the common case):

| key          | required | notes |
|--------------|----------|-------|
| `template`   | yes      | Relative source path. External `.askama`, `.j2` and `.txt` files use the checked template language. Other extensions copy verbatim, except legacy SSP sources, which require migration. |
| `outputPath` | yes      | Output path pattern with `{{placeholder}}` tokens (see below). |
| `binding`    | yes      | Which Smithy shapes drive this output (see below). |

**`type: "static"`** (copied without rendering):

| key          | required | notes |
|--------------|----------|-------|
| `filePath`   | yes      | Resource to copy. |
| `copyToPath` | yes      | Output path pattern (same placeholder rules). |

Static entries work in additional and replacement decks. They use service
paths and preserve bytes, including template delimiters in a `.txt` file.
**Fragment:** Add this entry to `shared` in `outputs.json` and place
`notice.txt` beside the deck:

```json
{
  "id": "consumer.notice",
  "artifactKind": "src",
  "type": "static",
  "filePath": "notice.txt",
  "copyToPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}_notice.txt"
}
```

### SQL enum side path

The bundled Python SQL renderer emits `enum` and `intEnum` files separately
from the deck. A full replacement must provide its own enum outputs if
needed. A model filter of `{ "kind": "enum" }` matches both kinds.

### Bindings

`binding.type` selects the shapes an output is expanded over:

```jsonc
{ "type": "service" }   // use a service placeholder for one file per service
{ "type": "once" }      // once within this output entry
{ "type": "operation", "filters": ["tagged"],        "groupBy": "tag" }
{ "type": "model",     "filters": [{ "kind": "enum" }], "groupBy": "none" }
```

Only `model` and `operation` bindings accept filters and grouping:

- `filters` (optional, default matches everything) — all atoms must match:
  - `"all"`, `"tagged"`, `"untagged"`
  - `{ "kind": "structure" | "union" | "enum" | "alias" }` (model bindings only)
- `groupBy` (optional, default `"none"`):
  - `"none"` — one output per matching shape
  - `"all"` — a single output over all matching shapes
  - `"tag"` — one output per distinct tag

### Output path placeholders

`outputPath` / `copyToPath` use `{{token}}` placeholders resolved from the language's naming conventions. Which tokens are available depends on the binding; a token left unresolved fails generation.

- Always: `{{rootNamespaceDir}}`
- Namespace-scoped: `{{smithyNamespaceDir}}` (`a.b` → `a/b`), `{{packageName}}`
- `service`, `operation` and static outputs: `{{serviceName}}`, `{{serviceClassName}}`, `{{serviceFileName}}`, `{{serviceModuleName}}`, `{{serviceNamespace}}`, `{{serviceShapeId}}`, `{{serviceVersion}}`
- Single `model`: `{{modelName}}`, `{{modelClassName}}`, `{{modelFileName}}`, `{{modelNamespace}}`, `{{modelShapeId}}`
- Single `operation`: `{{operationName}}`, `{{operationClassName}}`, `{{operationFileName}}`, `{{operationNamespace}}`, `{{operationShapeId}}`
- `groupBy: "tag"`: `{{tagName}}`

A `service` path without a service placeholder emits once per service
namespace. For `once` or grouped models spanning namespaces, omit namespace
placeholders. Use relative paths with `/` separators and no `..` components.

### Overrides

Set `overrides` to another output's `id` to replace it — the overridden output is dropped and the overriding one is kept. This lets a variant swap a `shared` default for a framework-specific implementation without redefining the rest of the deck. The same mechanism works across a bundled deck and an `additionalTemplatesDirectory` deck. Duplicate ids, self-overrides, and overrides pointing at an unknown id are rejected.

Duplicate resolved paths within a merged deck fail generation. Across
output entries, identical files at the same path coalesce; different bytes
at the same path cause an error.

### Validation & strictness

- A missing `outputs.json` for a configured template directory is reported as `missing codegen output deck: <path>`.
- Supply the sources referenced by active entries. Missing files and unsafe paths fail generation.
- If a primary deck defines variants, it must contain the selected keys. An additional deck can supply only the variants it extends.
- Unknown deck keys and unsupported bindings fail validation. See [template diagnostics](rust-custom-templates.md#diagnosing-errors) for expression and include errors.

### Example

```json
{
  "shared": [
    {
      "id": "custom.app",
      "artifactKind": "src",
      "template": "app_factory.askama",
      "outputPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}/app.py",
      "binding": { "type": "service" }
    },
    {
      "id": "custom.enum",
      "artifactKind": "src",
      "template": "models/enum.askama",
      "outputPath": "{{smithyNamespaceDir}}/{{modelFileName}}.py",
      "binding": { "type": "model", "filters": [ { "kind": "enum" } ], "groupBy": "none" }
    }
  ],
  "variants": {
    "fastapi": [
      {
        "id": "custom.routes",
        "artifactKind": "src",
        "template": "fastapi/routes.askama",
        "outputPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}/apis/{{tagName}}_api.py",
        "binding": { "type": "operation", "filters": [ "tagged" ], "groupBy": "tag" }
      }
    ]
  }
}
```

## Template authoring

See [Custom templates for the Rust generator](rust-custom-templates.md)
for includes, expressions, helpers and limits. The [external fixtures](../../rust/generator/templates/external/)
show additions, overrides and path collisions for HTTP and SQL.

## Publishing behavior

The [CLI](rust-install.md) contains bundled renderers, decks and resources.
Distribute external directories with your project, including their decks,
sources, includes and static files. The generator reads them on every run.
