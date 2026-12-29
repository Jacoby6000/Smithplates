# Custom templates

Add a README to a generated SQLite repository without replacing the
repository code. The [preview CLI](rust-install.md) reads your templates
on each run. You don't need a Rust compiler.

Working on HTTP? [Add a Python module](#add-a-file) or
[override a structure and port a Scala `.ssp` template](rust-inspect.md#try-a-structure-override).
To change an existing file without changing the output list,
[edit renderer sources](rust-custom-templates.md#edit-renderer-sources).

## Tutorial: append a custom artifact

Start in the [SQLite tutorial](../tutorials/sqlite.md) project with the
preview CLI. Keep `model/db.smithy`, `smithy-build.json`, `traits/` and
`tools/smithplates`. Run every command beside `smithy-build.json`.

You'll write a **template** for the file contents and a **deck**
(`outputs.json`) to select the data and destination. The data available
to the template is its **view**.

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

`shared` includes this output regardless of dialect. The `service` binding
and `{{serviceModuleName}}` give each repository its own file. The
[path placeholders](template-reference.md#output-path-placeholders) expand
to `example/db/widget_repository_README.md`. `src` puts it under the
`sourceOutputDir` you configure next.

### 3. Point the language SQL block at it

Replace the tutorial's `settings.json` with this file. `enableExternalTemplates`
allows Python generation to read local files. `additionalTemplatesDirectory`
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

If the deck or template isn't found, check the [directory and filenames](template-reference.md#validation-errors)
before using any files left by a previous build.

### 4. Check your first edit

```sh
cat build/smithy/source/smithplates/src/generated/example/db/widget_repository_README.md
```

Expect `example.db#WidgetRepository` and four methods: `create_widget`,
`get_widget`, `update_widget` and `delete_widget`.

Change the first line of `readme.askama` to
`# {{ service.name }} ({{ operations.len() }} methods)`. Repeat the build
and `cat` commands. The heading should read `# WidgetRepository (4 methods)`.
To find more fields, [inspect the README's view](rust-inspect.md).

<a id="add-a-file"></a>

## HTTP variant: add a Python module

In the [HTTP tutorial](../tutorials/http.md) project, add two settings
to `settings.json` without removing the server or client:

- Under `python`, set `enableExternalTemplates` to `true`.
- Inside `python` → `http` → `server`, set `additionalTemplatesDirectory`
  to `"views"`.

Run `mkdir -p views/parts` beside `smithy-build.json`. Save
`views/outputs.json` with a path inside the service package:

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

Save `views/operations.askama`. The include shares the template's view.
`-%}` trims the newline after the include.

```jinja
{% include "parts/header.txt" -%}
OPERATIONS = [
{% for op in operations %}    {{ json_quote(op.name) }},
{% endfor %}]
```

Save `views/parts/header.txt` with a final newline:

```jinja
# Generated for {{ service.id }}. Do not edit.
```

Build and check the module:

```sh
smithy build --projection source --plugin smithplates
cat build/smithy/source/smithplates/src/generated/example/api/widget_api/operation_names.py
```

Expect:

```python
# Generated for example.api#WidgetApi. Do not edit.
OPERATIONS = [
    "HealthCheck",
]
```

Change `json_quote(op.name)` to `json_quote(function(op.name))` and
repeat the commands. Expect `"health_check"`. Rerun the HTTP tutorial's
route check to verify the server still works.

## Reference

- [Output decks](template-reference.md): select files, bindings, paths and overrides.
- [Template language](rust-custom-templates.md): look up fields, expressions and helpers.
- [Inspect a planned file](rust-inspect.md): see the values for your model before rendering.
