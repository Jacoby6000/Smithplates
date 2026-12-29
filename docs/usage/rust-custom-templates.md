# Custom templates for the Rust generator

Give `smithplates` a directory containing `outputs.json` and UTF-8 template
sources. The executable parses a subset of Askama, checks each planned
template against its binding, then interprets the checked expressions. It
needs no Cargo, rustup, repository checkout or network access. Edit a source
or include and run the same command again.

## Add a file

For a Python HTTP server, save this language configuration in `settings.json`:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "http": {
      "rootNamespace": "",
      "server": {
        "webFramework": "fastapi",
        "additionalTemplatesDirectory": "views"
      },
      "outputs": [
        { "sourceOutputDir": "src", "testOutputDir": "tests" }
      ]
    }
  }
}
```

`rootNamespace: ""` lets Python import the modules directly from `src/`
when that directory is on `PYTHONPATH`.
`enableExternalTemplates` opts the language into filesystem directories.
Set `additionalTemplatesDirectory` on `http.server`, `http.client` or `sql`
to append a deck. Paths are relative to `SMITHY_ROOT_DIR`, which defaults
to the working directory. Use trusted sources: templates control the code
you generate. Review generated files before running them.

Create `views/outputs.json`:

```json
{
  "shared": [
    {
      "id": "example.operation_names",
      "artifactKind": "src",
      "template": "operations.askama",
      "outputPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}/operation_names.py",
      "binding": { "type": "service" }
    }
  ]
}
```

`outputPath` uses deck placeholders. Inside a source file, `{{ ... }}`
uses the typed variables and helpers below.

Create `views/operations.askama`:

```jinja
{% include "parts/header.txt" -%}
OPERATIONS = [
{% for op in operations %}    {{ json_quote(op.name) }},
{% endfor %}]
```

Create `views/parts/header.txt` with a final newline:

```jinja
# Generated for {{ service.id }}. Do not edit.
```

Run the generator with a projected Smithy 2.0 JSON model:

```sh
smithplates --settings settings.json --output build < model.json
```

For `example#Catalog`, look in `build/src/example/catalog/operation_names.py`.
To see the bindings for that file, use the planned path **without** `build/`:

```sh
smithplates --settings settings.json \
  --inspect src/example/catalog/operation_names.py < model.json
```

Inspection returns a JSON array of contexts with `types` and `values`.
It skips template evaluation and writes no generated files. Use it while
debugging a template that fails to render.

## Override or replace

To replace an artifact, give the new entry its own `id` and add
`"overrides": "<existing-id>"`. Keep its binding and output path when
other generated files import it. See the [SQL protocol override](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json)
and its [source](../../rust/generator/templates/external/sql-additional-templates-override/service_protocol.askama).
Two active artifacts resolving to the same path fail generation.

Use `templateDirectory` for a complete replacement deck. For a new language,
also provide a `base_config.json` next to each replacement deck. The language
uses one naming and type configuration across targets. See the
[Rust configuration](../../templates/rust/base_config.json) for the schema.
The optional `namingStrategy.modelNameRemaps` object replaces individual
names before applying the class and file naming conventions. For example,
[Python HTTP](../../templates/python/base_config.json) protects implicit module
attributes. Python SQL keeps its existing class and module names.

External `.askama`, `.txt` and `.j2` templates use the same checked syntax.
The generator preserves literal text, including final newlines, and adds no
header or escaping. Use `type: "static"` to copy a file verbatim, including
a `.txt` file. Other template extensions are copied verbatim except `.ssp`,
which requires migration. Replace Scala declarations, code and `${...}`
interpolation with typed expressions, loops and includes; update `template`
in `outputs.json` to the new filename.

## Edit renderer sources

To edit an existing page while keeping the bundled output plan,
copy `generator/templates` from the matching source archive to `pages/`
in your project. In a checkout the directory is
[`rust/generator/templates`](../../rust/generator/templates/). Keep the
subdirectories intact. Set `enableExternalTemplates` and
`templateSourcesDirectory` for each language you want to customize:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "templateSourcesDirectory": "pages",
    "http": {
      "server": { "webFramework": "fastapi" },
      "outputs": [{ "sourceOutputDir": "src", "testOutputDir": "tests" }]
    }
  }
}
```

For example, add `# Generated structure: {{ class }}` to the first line of
`pages/py_models/structure.py`. Run the same command again. Every structure
module now names its generated class in a comment. No Rust tools are needed.

| Settings key | Directories under `pages/` |
| --- | --- |
| `python` | `py_models`, `py_bindings`, `fastapi`, `httpx`, `sql_models`, `sql_repo`, `sql_support` |
| `typescript` | `ts_models` and `ts_client` for fetch and axios |
| `rust` | `reqwest` for the async client and models |

For TypeScript, try adding `// Generated structure: {{ class }}` to
`ts_models/structure.ts`. For Rust, add a comment above the generated client
in `reqwest/client.rs.askama`. Run generation again and check the changed
files before compiling the client.

- The directory supplies pages, fragments and verbatim helpers. Each selected source
  must exist. Missing files and type errors stop generation. A new call
  reloads the sources, including when reusing a `Generator`.
- If any selected operation uses authentication or `@signedBy`, the HTTP
  pages, includes and helpers used by that generation must match the
  bundled sources byte-for-byte. This includes Rust HTTP models supplied by a
  SQL deck, even when no HTTP output selects the service or its models.
  You can still edit SQL sources in the same project.
- Page variables come from the renderer for that file. Start with the fields
  and methods in the matching version of the page. These can change between
  versions. `--inspect` describes the neutral deck binding. It does not
  expose the renderer's internal fields.
- Page includes start at `pages/`. As in bundled Askama, a single trailing
  newline is stripped from each parsed file. Verbatim helpers retain it.
  Pages also support loops over pairs, `optional.iter()` and the
  methods exposed for their specific types.
- `ts_models/index.ts` is both the namespace index and a shared header.
  Use expressions that work without model fields there. The helper
  `ts_client/model_validation.ts` is copied verbatim. In `reqwest` pages,
  `rust.quote(text)` produces a Rust string literal with quotes and escapes.
- The bundled decks, static deck assets, SQL migrations and Rust code that
  prepares data or assembles fragments stay in the executable. Additional
  decks and overrides still use their own directories and the variables below.

## Variables and fields

`Text`, `Bool` and `Int` can be printed. Use `for` to read a `List` and
`if let Some(...)` to unpack an `Optional`. `Int` is a nonnegative integer.

| Variable | Type and availability |
| --- | --- |
| `id`, `template` | Output ID and relative source path, both `Text` |
| `language`, `role`, `variant`, `package` | Selected language, deck role, variant and resolved package, all `Text` |
| `service` | `Service` for the current output |
| `operations`, `models` | `List(Operation)` and `List(Model)`; grouping limits the corresponding list |
| `tag` | `Optional(Text)` for a tag group |
| `model` or `operation` | Single subject of a `model` or `operation` binding with no grouping; `subject` is an alias |
| `sql_protocol` | `Protocol` for Python SQL outputs |

`Service`, `Operation` and `Model` have `id` (absolute Smithy ID), `name`
(simple Smithy name), `namespace`, `documentation` (`Optional(Text)`),
`tags` (`List(Text)`) and `traits` (`List(Trait)`).

| Type | Additional fields |
| --- | --- |
| `Service` | `version: Optional(Text)`, `operations`, `models`, `errors: List(Model)` |
| `Operation` | `input`, `output`: `Optional(Model)` (`Unit` is absent); `errors: List(Model)` declared on this operation |
| `Model` | `kind` (Smithy shape type), `ty` (rendered type), `fields: List(Field)` |
| `Field` | `name` (generated identifier), `smithy_name`, `wire`, `target` (absolute ID), `ty` (rendered type), `optional: Bool`, `documentation`, `traits` |
| `Trait` | `id`, `name`, `namespace`, `value: Node` |
| `Node` | `json: Text` (serialized trait value) |
| `Protocol` | `operations: List(Method)`, `results: List(ResultModel)`, `imports: List(Import)`, `datetime`, `decimal` and `uuid` flags. When `uuid` is true, import `uuid` using the binding in `uuid_module: Text` to avoid model name collisions. |
| `Method` | `name`, `response` (Python annotation), `parameters: List(Parameter)` in binding order |
| `ResultModel` | `name`, `fields: List(Parameter)` |
| `Parameter` | `name`, `ty` (Python annotation) |
| `Import` | `module`, `names: List(Text)`, `grouped: Bool` |

Structure fields use the member naming convention. A member is optional
when it lacks `@required`, has a default or has `@clientOptional`.
Union variants and enum values use the class naming convention and are
never optional. `wire` is the JSON name, enum value or original Smithy
name. Integer enum values appear as decimal text.

For example, the following fragment works with a single structure binding:

```jinja
pub struct {{ class(model.name) }} {
{% for field in model.fields %}    #[serde(rename = {{ quote(field.wire) }})]
    pub {{ field.name }}: {{ field.ty }},
{% endfor %}}
```

## Expressions and control flow

- `{{ expression }}` prints a scalar. Use double-quoted strings with common
  escapes such as `\"`, `\\`, `\n` and `\t`, decimal integers, `true` or
  `false`. Compare like scalar types with `==`, `!=`, `<`, `<=`, `>` or `>=`.
  Boolean operators are `!`, `&&` and `||`. Parentheses group expressions.
- `{% let local = expression %}` creates an immutable local. Bindings are
  scoped to their block or included file.
- `{% if condition %}...{% else if condition %}...{% else %}...{% endif %}`
  requires Boolean conditions. Use `{% if let Some(v) = service.version %}`
  to read `v` inside that branch. Options also have `.is_some()` and `.is_none()`.
- `{% for item in models %}...{% else %}...{% endfor %}` runs `else` for
  an empty list. `loop.index` starts at 1, `loop.index0` at 0. `loop.first`
  and `loop.last` are Boolean.
- `{% include "parts/name.txt" %}` resolves relative to the including file.
  The fragment sees the caller's locals. Use `/` separators. Absolute paths,
  `.` and `..` components, symlinks escaping the directory and include cycles
  fail validation.
- `{# comment #}` emits nothing. `{% raw %}{{ literal }}{% endraw %}`
  emits literal delimiters. Use `-` just inside a delimiter to remove adjacent
  literal whitespace, `~` to reduce it to a space or newline, and `+` to preserve it.
- Only the listed operations are available. Rust code, arbitrary functions,
  macros, filters, dynamic includes and template inheritance are unsupported.

## Helpers

| Call | Result |
| --- | --- |
| `quote(text)` | Rust string literal |
| `json_quote(text)` | JSON string literal, including quotes |
| `name(id)`, `namespace(id)` | Parts of an absolute Smithy ID |
| `class(text)`, `member(text)`, `function(text)`, `constant(text)`, `file(text)`, `package(text)` | Language naming convention applied to the input |
| `render_type(id, optional)` | Type for an absolute shape ID and Boolean optionality |
| `text.len()`, `list.len()` | UTF-8 byte count or element count |
| `text.is_empty()`, `list.is_empty()`, `text.contains(text)` | Boolean test |

Helpers also accept a `crate::` prefix. `&` before a value leaves its type
unchanged. For example, `crate::quote(&service.id)` and `quote(service.id)`
produce the same result.

Services, operations, models and fields support `.has_trait(id)` and
`.get_trait(id)`. The latter returns `Optional(Node)`. Read object members
with `.get(key)` and unpack values with `.as_str()`, `.as_bool()` or
`.as_array()` (`Optional(List(Node))`). Each returns an option. For example:

```jinja
{% if let Some(meta) = service.get_trait("example#custom") %}
{% if let Some(prefix) = meta.get("prefix") %}
{% if let Some(text) = prefix.as_str() %}PREFIX = {{ json_quote(text) }}{% endif %}
{% endif %}
{% endif %}
```

## Diagnosing errors

Checking covers both sides of Boolean expressions, every conditional branch,
empty loop bodies and all referenced includes, even under `if false`.
For example, `{{ class(true) }}` in `parts/header.txt` fails with the fragment
path, line, column and `` `class` expected Text, got Bool ``. The diagnostic
also identifies the include site. Correct the source and rerun generation.
Files outside the selected template's include tree are not checked by that render.

Per render, the generator allows up to 16 files on the include stack, 48
nested blocks, a 4 MiB expanded source budget (including 256 bytes per file
use), 4 MiB per text expression, two million execution steps and 32 MiB of
output. Askama's parser also limits expression complexity.
