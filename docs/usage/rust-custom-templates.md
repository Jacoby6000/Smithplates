# Template language reference

<a id="custom-templates-for-the-rust-generator"></a>
<a id="write-type-checked-templates"></a>

The [output deck](template-reference.md#bindings) selects the typed data
available to a template. [Inspect a planned file](rust-inspect.md) to see
its values. For a first example, start with [Custom templates](custom-templates.md).

[Fields](#variables-and-fields) · [Syntax](#expressions-and-control-flow) · [Helpers](#helpers) · [Errors and limits](#diagnosing-errors) · [Renderer sources](#edit-renderer-sources)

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

**Fragment:** Inside the [HTTP module's](custom-templates.md#add-a-file)
`for op in operations` loop, print the HTTP method as a Python comment
if present:

```jinja
{% if let Some(http) = op.get_trait("smithy.api#http") %}
{% if let Some(method) = http.get("method") %}
{% if let Some(text) = method.as_str() %}    # {{ text }}{% endif %}
{% endif %}
{% endif %}
```

## Diagnosing errors

Diagnostics identify the file, line, column and include site. For example,
`{{ class(true) }}` fails with `` `class` expected Text, got Bool ``.
Pass a text field instead: `{{ class(service.name) }}`.
See [Diagnose a failure](rust-inspect.md#diagnose-a-failure) for an
include error and recovery.

Smithplates checks both sides of Boolean expressions, every branch
(even `if false`), loop bodies for empty lists and all referenced includes.
It checks only the selected template and its includes.
Type checking covers the template expressions. Run your language's tests
or compiler on the code they produce.

Each render allows 16 files on the include stack, 48 nested blocks,
4 MiB of expanded source (including 256 bytes per file use), 4 MiB per
text expression, two million execution steps and 32 MiB of output.
The Askama parser also limits expression complexity.

## Edit renderer sources

`templateSourcesDirectory` changes the text of bundled files without
changing the output plan. Each renderer source (**page**) receives
file-specific fields instead of the deck view above. For example,
the Python structure page receives the class name as `class`.

| Language setting | Directories inside `pages/` |
| --- | --- |
| `python` | `py_models`, `py_bindings`, `fastapi`, `httpx`, `sql_models`, `sql_repo`, `sql_support` |
| `typescript` | `ts_models`, `ts_client` for Fetch and Axios |
| `rust` | `reqwest` for the async client and models, `bindings` for [GET requests](rust-http-client.md#get-payloads), `ureq` for blocking calls |

### Check a Python structure page

In the [HTTP tutorial](../tutorials/http.md) project, use the source
archive from the **same build** as your CLI.
[Verify the archive](rust-embedding.md#check-the-source-workspace)
and stop before the Cargo commands. For preview `0.1.0`, run from the
project root with the archive in `download/` and no existing `pages/`:

```sh
tar -xzf download/smithplates-0.1.0-src.tar.gz -C download
cp -R download/smithplates-0.1.0-src/generator/templates pages
```

In the matching checkout, copy the [page mirrors](../../rust/generator/templates/)
from `rust/generator/templates/` to `pages/` instead. Keep all subdirectories.
The bundled generators don't read edits to the mirrors automatically.

In `settings.json`, set `enableExternalTemplates` to `true` and
`templateSourcesDirectory` to `"pages"` directly under `python`.
Insert `# Generated structure: {{ class }}` as the first line of
`pages/py_models/structure.py`. Rebuild and check the output:

```sh
smithy build --projection source --plugin smithplates
head -n 1 build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
```

Expect `# Generated structure: HealthCheckOutput`. Edit the copy under
`pages/` each time. The next run reloads the files, even when a host
reuses a `Generator`.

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
  Additional decks and overrides use their own sources and the deck view.
