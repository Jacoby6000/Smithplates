# Inspect and port a template

Use `--inspect` to find the variables available to one generated file.
The [prebuilt CLI preview](rust-install.md) plans the files and prints
the matching [view](rust-custom-templates.md#variables-and-fields) as JSON.
It skips template evaluation and writes no generated files. You can inspect
a view even when an expression in the template fails to type-check.

Porting a Scala `.ssp` file? [Try a structure override](#try-a-structure-override)
in a separate directory. That example includes its own model and settings.

## Inspect a file from your project

Start beside `smithy-build.json` after adding the
[SQL README](custom-templates.md#tutorial-append-a-custom-artifact)
or [HTTP operation list](custom-templates.md#add-a-file).
Use Java Smithy 1.71.0 to assemble the tutorial sources and traits:

```sh
smithy ast --no-config traits/*.smithy model > model.json
```

This command uses the files you name and skips the build configuration.
For a project with transforms or dependencies, use the
[projected JSON from your build](rust-run.md#run-directly) instead.
Keep the model and inspection output local: documentation and trait
values can contain application data.

Choose the command for the file you added. Pass its **planned output path**
to `--inspect`. Drop the prefix
`build/smithy/source/smithplates/` and keep `sourceOutputDir` or
`testOutputDir`. Omit `--output` and `--openapi`.

### Inspect the SQL README

```sh
./tools/smithplates --settings settings.json \
  --inspect src/generated/example/db/widget_repository_README.md < model.json
```

In the first array element, look for `types.service` equal to `Service`,
`values.service.id` equal to `example.db#WidgetRepository` and four items
in `values.operations`. `values.sql_protocol.operations` shows the
Python method signatures.

### Inspect the HTTP operation list

```sh
./tools/smithplates --settings settings.json \
  --inspect src/generated/example/api/widget_api/operation_names.py < model.json
```

Expect `values.service.id` to be `example.api#WidgetApi` and the first
operation's `name` to be `HealthCheck`.

### Turn the JSON into a template expression

- `types` describes the variables. `values` shows the data for this
  render. In a template, use `{{ service.id }}` to print `values.service.id`.
  Leave out the `values.` prefix.
- `types.operations` is `List(Operation)`. Loop over `operations` and
  read `op.name` on each item. The JSON lists operations and models at
  the top level to avoid repeating them under `service`.
- A `null` optional is absent. Use `if let Some(...)` to read an
  [optional field](rust-custom-templates.md#expressions-and-control-flow).
- Each matching render has its own array element. If multiple output
  configurations share a destination, check `values.id` and `values.role`
  before editing.

`no template planned for ...` means the path didn't match a render.
Check the filename, settings, selectors and output root. Static copies,
migration SQL and bundled Java table entities have no deck template view.
For bundled pages, inspection shows the deck binding only. See
[renderer sources](rust-custom-templates.md#edit-renderer-sources)
for page-specific fields.

## Try a structure override

Port a [Scala 0.12.1 SSP template](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/python/src/http/server-override/custom_structure.ssp)
for a [Ping response](../../templates/python/tests/http-additional-templates-override/smithy/).
The [override](template-reference.md#overrides) replaces the generated
Python class with comments showing its field types. Don't use this output
in your application.

Use Java Smithy 1.71.0 and a project with `tools/smithplates` and `traits/`
from [installation](rust-install.md). From the project root, create a
directory and stay there for the rest of the exercise:

```sh
mkdir inspect-demo
cd inspect-demo
mkdir views
```

### Assemble the response model

Save `ping.smithy`:

```smithy
$version: "2.0"
namespace example

use smithplates.codegen.http#httpService
use smithy.api#http
use smithy.api#readonly
use smithy.api#tags

@httpService
service PingApi {
    version: "1"
    operations: [Ping]
}

@tags(["ping"])
@http(method: "GET", uri: "/ping", code: 200)
@readonly
operation Ping {
    output: PingOutput
}

structure PingOutput {
    @required
    message: String
}
```

```sh
smithy ast --no-config ../traits/*.smithy ping.smithy > model.json
```

### Configure the server

Save `settings.json` inside `inspect-demo`:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "http": {
      "server": {
        "webFramework": "fastapi",
        "additionalTemplatesDirectory": "views"
      },
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "test"}]
    }
  }
}
```

### Keep the binding and change the source

Save `views/outputs.json`. Keep the [old deck's](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/python/src/http/server-override/outputs.json)
ID, override target, path and binding. Change the source extension from
`.ssp` to `.askama`.

```json
{
  "shared": [
    {
      "id": "custom.http.models.structure",
      "artifactKind": "src",
      "overrides": "python.http.models.structure",
      "template": "custom_structure.askama",
      "outputPath": "{{smithyNamespaceDir}}/{{modelFileName}}",
      "binding": {
        "type": "model",
        "filters": [{"kind": "structure"}],
        "groupBy": "none"
      }
    }
  ]
}
```

### Inspect one structure

The source must exist for planning. Create an empty file, then inspect
the path the deck selects:

```sh
touch views/custom_structure.askama
file=src/generated/example/ping_output.py
../tools/smithplates --settings settings.json --inspect "$file" < model.json
```

Expect `types.model` to be `Model` and `values.model.id` to be
`example#PingOutput`. Inside `values.model.fields`, look for `message`
with `ty` equal to `str` and `optional` equal to `false`. This binding
selects one structure at a time, so the template can use `model` directly.

### Replace the Scala expression and render

Replace `ctx.conventions.className(ctx.subject.id)` with
`class(model.name)`. Move the field line to an include. The loop makes
`field` available inside `field.txt`.

```sh
cat > views/custom_structure.askama <<'EOF'
# {{ class(model.name) }}
{% for field in model.fields %}{% include "field.txt" %}{% endfor -%}
EOF
echo '# {{ field.name }}: {{ field.ty }}' > views/field.txt
render() {
  ../tools/smithplates --settings settings.json --output out < model.json
}
render && cat "out/$file"
```

Expect:

```python
# PingOutput
# message: str
```

Change just the include and render again in the same shell:

```sh
echo '# {{ field.name }} optional={{ field.optional }}' > views/field.txt
render && grep -Fx '# message optional=false' "out/$file"
```

Expect `# message optional=false`. This file contains only comments.
To keep the bundled model and generate separate notes, remove `overrides`,
set `outputPath` to `notes/{{modelName}}.txt` and generate into a fresh
output directory.

## Diagnose a failure

In `inspect-demo`, deliberately introduce a bad field in a branch that
never runs:

```sh
echo '{% if false %}{{ field.missing }}{% endif %}' > views/field.txt
render
```

Expect a nonzero exit. Find `field.txt:1:` and the unknown field in
stderr, then the include site in `custom_structure.askama`. Smithplates
[checks inactive branches](rust-custom-templates.md#diagnosing-errors).
The previous output remains on disk. Check the command's exit status
before using it.

Restore a field from the inspected view and verify the result:

```sh
echo '# {{ field.name }}: {{ field.ty }}' > views/field.txt
render && grep -Fx '# message: str' "out/$file"
```

For a further edit, [read the applied trait](rust-custom-templates.md#read-applied-traits)
`smithy.api#required` on `field`. Its presence explains why `message`
is required here.
