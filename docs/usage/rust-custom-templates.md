# Write type-checked templates

<a id="custom-templates-for-the-rust-generator"></a>

Use the [prebuilt CLI preview](rust-install.md) to generate a Python list
of operation names for `GET /health`. You'll edit a template, include a
header and check the result. The CLI reads your files on each run and
checks expressions against the types in the [template view](#variables-and-fields).
You need no Rust compiler, checkout or network access to render them.

For a SQLite project, start with the [repository README](custom-templates.md#tutorial-append-a-custom-artifact).
To change a file the CLI already produces, see [Override or replace](#override-or-replace)
or [Edit renderer sources](#edit-renderer-sources).

## Add a file

Start in the [HTTP quickstart](getting-started.md#http-quickstart) project
with the preview CLI and `model/api.smithy`. Run commands from the directory
containing `smithy-build.json`. Keep your generated server and client.

### Select an additional deck

Replace `settings.json` with this file. The Python setting permits local
templates. The server setting adds `views/outputs.json` to its output list.

```json
{
  "python": {
    "enableExternalTemplates": true,
    "http": {
      "server": {
        "webFramework": "fastapi",
        "additionalTemplatesDirectory": "views"
      },
      "client": { "httpLibrary": "httpx" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

Create the directories:

```sh
mkdir -p views/parts
```

Save `views/outputs.json`. The `service` binding gives your template the
service and its list of operations. The [path placeholders](custom-templates.md#output-path-placeholders)
put one `operation_names.py` in each service's package.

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

### Write the module

Save `views/operations.askama`. The loop prints a quoted name for each
operation. `-%}` trims the newline after the include.

```jinja
{% include "parts/header.txt" -%}
OPERATIONS = [
{% for op in operations %}    {{ json_quote(op.name) }},
{% endfor %}]
```

### Include the header

Save `views/parts/header.txt` with a newline at the end. This included
file can use the same variables as the main template.

```jinja
# Generated for {{ service.id }}. Do not edit.
```

### Generate and edit

```sh
smithy build --projection source --plugin smithplates
cat build/smithy/source/smithplates/src/generated/example/api/widget_api/operation_names.py
```

After a successful build, expect:

```python
# Generated for example.api#WidgetApi. Do not edit.
OPERATIONS = [
    "HealthCheck",
]
```

To list Python method names, change `json_quote(op.name)` to
`json_quote(function(op.name))` in `views/operations.askama`. Repeat
the commands. The list should now contain `"health_check"`.
Run the [HTTP check](getting-started.md#minimal-http-wiring-python)
again to verify the route still works.

If you need a different field, [inspect the view](rust-inspect.md)
for `src/generated/example/api/widget_api/operation_names.py`.

## Override or replace

- **One file:** follow the [deck override rules](custom-templates.md#overrides).
  Keep imports working by preserving the destination and all symbols the
  rest of the generated code uses. [Try a structure override](rust-inspect.md#try-a-structure-override)
  in a separate output directory.
- **A whole target:** use `templateDirectory` with a complete
  [deck](custom-templates.md#output-deck-outputsjson) and its sources.
  For a new language, provide the same `base_config.json` in each replacement
  directory to define naming and type conventions. See the
  [Rust example](../../templates/rust/base_config.json).

For authentication or `@signedBy`, keep the supported bundled HTTP
implementation. Smithplates rejects custom HTTP replacements and overrides
that would bypass it. The [Java SQL entity](java-jpa.md) uses a table
view and can't be overridden by a service template.

## Edit renderer sources

Use `templateSourcesDirectory` when you want to change the text of a
bundled file while keeping the same output plan. A renderer source (a
**page**) gets fields prepared specifically for that file. For example,
the Python structure page receives the class name as `class`.

[Verify the source archive](rust-embedding.md#check-the-source-workspace)
from the **same build** as your CLI. Stop after the checksum checks, before
any Cargo commands. For preview `0.1.0`, run from your project root with
the archive in `download/` and no existing `pages/`:

```sh
tar -xzf download/smithplates-0.1.0-src.tar.gz -C download
cp -R download/smithplates-0.1.0-src/generator/templates pages
```

In a checkout, copy [`rust/generator/templates/`](../../rust/generator/templates/)
to `pages/` instead. Keep all subdirectories.

### Check a Python structure page

**Fragment:** In the HTTP example's `settings.json`, insert
`"templateSourcesDirectory": "pages",` after `"enableExternalTemplates": true,`.
Insert `# Generated structure: {{ class }}` as the first line of
`pages/py_models/structure.py`. Rebuild and check the output:

```sh
smithy build --projection source --plugin smithplates
head -n 1 build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
```

Expect `# Generated structure: HealthCheckOutput`. Edit the copy under
`pages/` each time. The next run reloads the files, even when a host
reuses a `Generator`.

| Language setting | Directories inside `pages/` |
| --- | --- |
| `python` | `py_models`, `py_bindings`, `fastapi`, `httpx`, `sql_models`, `sql_repo`, `sql_support` |
| `typescript` | `ts_models`, `ts_client` for Fetch and Axios |
| `rust` | `reqwest` for the async client and models |

For TypeScript, try `// Generated structure: {{ class }}` in
`ts_models/structure.ts`. For Rust, add a comment in `reqwest/client.rs.askama`.
Check the output before compiling it.

### Renderer source limits

- Supply every selected page, include and verbatim helper. Missing files
  and type errors stop generation. Start with the fields and methods in
  the matching page; they can change between versions. `--inspect` shows
  the deck view only.
- If any selected operation uses authentication or `@signedBy`, the HTTP
  pages, includes and helpers used in that generation must match the bundled
  bytes exactly. This also covers Rust HTTP models supplied by a SQL deck,
  even without an HTTP output selecting those services or models. You
  can still edit SQL pages.
- Page includes start at `pages/`. Each parsed page or include loses one
  trailing newline. Verbatim helpers keep it. Pages support loops over
  pairs and the methods exposed by each page's types.
- `ts_models/index.ts` doubles as a shared header. Use expressions that
  work without model fields. `ts_client/model_validation.ts` copies
  verbatim. In `reqwest` pages, `rust.quote(text)` emits a Rust string literal.
- Bundled decks, static deck assets, SQL migration generation and the code
  that prepares data or assembles fragments stay in the executable.
  Additional decks and overrides use their own sources and the view below.

## Variables and fields

In a deck template, `{{ service.name }}` prints text. You can also print
`Bool` and `Int` (nonnegative integers). Loop over a `List` with `for`.
Unpack an `Optional` with `if let Some(...)` before using its value.
For example, `operations` is a list of `Operation` records; `op.name`
inside the loop is `Text`.

| Variable | Type and availability |
| --- | --- |
| `id`, `template` | `Text`: output ID and relative source path |
| `language`, `role`, `variant`, `package` | `Text`: language, deck role, variant and resolved package |
| `service` | `Service` for this file |
| `operations`, `models` | `List(Operation)`, `List(Model)`; a group narrows the corresponding list |
| `tag` | `Optional(Text)` with a value for a tag group |
| `model`, `operation` | `Model` or `Operation` for a single ungrouped subject of that binding type. `subject` aliases it. |
| `sql_protocol` | `Protocol` for Python SQL outputs |

`Service`, `Operation` and `Model` share `id` (absolute Smithy ID),
`name` (simple name), `namespace`, `documentation: Optional(Text)`,
`tags: List(Text)` and `traits: List(Trait)`.

| Type | Other fields |
| --- | --- |
| `Service` | `version: Optional(Text)`, `operations`, `models`, `errors: List(Model)` |
| `Operation` | `input`, `output`: `Optional(Model)` (`Unit` is absent); `errors: List(Model)` declared on this operation |
| `Model` | `kind` (Smithy shape type), `ty` (rendered type), `fields: List(Field)` |
| `Field` | `name` (generated identifier), `smithy_name`, `wire`, `target` (absolute ID), `ty` (rendered type), `optional: Bool`, `documentation`, `traits` |
| `Trait` | `id`, `name`, `namespace`, `value: Node` |
| `Node` | `json: Text` (serialized trait value) |

Structure fields use the member naming convention. A member is optional
if it lacks `@required`, has a default or has `@clientOptional`. Union
variants and enum values use class naming and are never optional. `wire`
holds the JSON name, enum value or original Smithy name. Integer enum
values appear as decimal text.

**Fragment:** In a single-model template for Rust structures, use `wire`
for the serialized key and `name` for the generated identifier:

```jinja
pub struct {{ class(model.name) }} {
{% for field in model.fields %}    #[serde(rename = {{ quote(field.wire) }})]
    pub {{ field.name }}: {{ field.ty }},
{% endfor %}}
```

### Python SQL protocol fields

Use `sql_protocol` for the Python method signatures in a
[repository protocol](../../rust/generator/templates/external/sql-additional-templates-override/service_protocol.askama).

| Type | Fields |
| --- | --- |
| `Protocol` | `operations: List(Method)`, `results: List(ResultModel)`, `imports: List(Import)`, `datetime`, `decimal`, `uuid` flags and `uuid_module: Text` |
| `Method` | `name`, `response` (Python annotation), `parameters: List(Parameter)` in binding order |
| `ResultModel` | `name`, `fields: List(Parameter)` |
| `Parameter` | `name`, `ty` (Python annotation) |
| `Import` | `module`, `names: List(Text)`, `grouped: Bool` |

When `uuid` is true, import `uuid` using the binding in `uuid_module`
to avoid collisions with model names.

## Expressions and control flow

External deck templates use a checked subset of Askama. Write UTF-8.
Smithplates preserves literal text and final newlines, adds no header
and applies no automatic escaping. Choose a [quoting helper](#helpers)
for your output language.

| Task | Syntax |
| --- | --- |
| Print a scalar | `{{ expression }}`. Literals include double-quoted strings with escapes such as `\"`, `\\`, `\n`, `\t`; decimal integers; `true` and `false`. |
| Compare like scalar types | `==`, `!=`, `<`, `<=`, `>` and `>=`. Combine Boolean tests with `!`, `&&`, `\|\|` and parentheses. |
| Name a value | `{% let local = expression %}`. A local is immutable and scoped to its block or included file. |
| Branch on a Boolean | `{% if condition %}...{% else if condition %}...{% else %}...{% endif %}` |
| Unpack an option | `{% if let Some(v) = service.version %}{{ v }}{% endif %}`. Test with `.is_some()` or `.is_none()`, or loop over `.iter()`. |
| Loop over a list | `{% for item in models %}...{% else %}...{% endfor %}`. `else` handles an empty list. `loop.index` starts at 1, `loop.index0` at 0. `loop.first` and `loop.last` are Boolean. |
| Include another file | `{% include "parts/header.txt" %}`. The included file sees the caller's locals. |
| Omit a comment or print literal delimiters | `{# comment #}` or `{% raw %}{{ literal }}{% endraw %}` |

Inside a delimiter, `-` removes adjacent literal whitespace, `~` reduces
it to a space or newline and `+` preserves it. Resolve deck includes
relative to the including file using `/`. Absolute paths, `.` and `..`
components, symlinks escaping the directory and include cycles fail.
The language excludes Rust code, arbitrary functions, macros, filters,
dynamic includes and inheritance.

## Helpers

| Call | Result |
| --- | --- |
| `quote(text)`, `json_quote(text)` | Rust or JSON string literal, including quotes and escapes |
| `name(id)`, `namespace(id)` | Simple name or namespace from an absolute Smithy ID |
| `class(text)`, `member(text)`, `function(text)`, `constant(text)`, `file(text)`, `package(text)` | Input converted using the language's naming convention |
| `render_type(id, optional)` | Rendered type for an absolute shape ID and Boolean optionality |
| `text.len()`, `list.len()` | UTF-8 byte count or element count |
| `text.is_empty()`, `list.is_empty()`, `text.contains(text)` | Boolean test |

Helpers accept an optional `crate::` prefix. `&` before a value leaves
its type unchanged. `crate::quote(&service.id)` and `quote(service.id)`
give the same result.

### Read applied traits

Use `.has_trait(id)` on a service, operation, model or field to test
for a trait. `.get_trait(id)` returns `Optional(Node)`. Inspect `node.json`
for the complete JSON representation, including nested objects and numbers.
To read part of the value, unpack each optional result: `.get(key)`,
`.as_str()`, `.as_bool()` or `.as_array()` (a list of nodes).

**Fragment:** Inside the loop in `views/operations.askama`, print a Python
comment with the HTTP method if present:

```jinja
{% if let Some(http) = op.get_trait("smithy.api#http") %}
{% if let Some(method) = http.get("method") %}
{% if let Some(text) = method.as_str() %}    # {{ text }}{% endif %}
{% endif %}
{% endif %}
```

## Diagnosing errors

In `views/parts/header.txt`, replace `{{ service.id }}` with
`{{ class(true) }}`. Rebuild. Expect a
nonzero exit and `` `class` expected Text, got Bool ``. The diagnostic
identifies the file, line, column and include site. Change the expression
to `{{ class(service.name) }}` and rebuild before using the output.

Smithplates checks both sides of Boolean expressions, every branch
(even `if false`), loop bodies for empty lists and all referenced includes.
It checks only the selected template and its includes.
Type checking covers the template expressions. Run your language's tests
or compiler on the code they produce.

Each render allows 16 files on the include stack, 48 nested blocks,
4 MiB of expanded source (including 256 bytes per file use), 4 MiB per
text expression, two million execution steps and 32 MiB of output.
The Askama parser also limits expression complexity.
