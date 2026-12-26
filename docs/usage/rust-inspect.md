# Inspect and port a template

Use the [installed command](rust-install.md) to check which values a
template will receive. `--inspect` takes a generated path relative to the
output directory, including `sourceOutputDir` or `testOutputDir`. It prints
JSON without evaluating the template or writing files. Keep the result local:
documentation and trait values can contain application data.

## Try a structure override

This example uses the [Ping model](../../templates/python/tests/http-additional-templates-override/smithy/)
and the [ported override](../../rust/generator/templates/external/http-additional-templates-override/).
Install Java Smithy 1.71.0 and put the prebuilt `smithplates` command on
`PATH`. Start at the repository root:

```sh
work=$(mktemp -d)
cp -R rust/generator/templates/external/http-additional-templates-override "$work/views"
smithy ast --no-config rust/traits/models/*.smithy \
  templates/python/tests/http-additional-templates-override/smithy > "$work/model.json"
cd "$work"
cat > settings.json <<'JSON'
{
  "python": {
    "enableExternalTemplates": true,
    "http": {
      "server": {"webFramework":"fastapi","additionalTemplatesDirectory":"views"},
      "outputs": [{"sourceOutputDir":"src/generated","testOutputDir":"test"}]
    }
  }
}
JSON
file=src/generated/example/ping_output.py
smithplates --settings settings.json --inspect "$file" < model.json
```

Each matching render has a `types` map and a `values` map. An array keeps
multiple matches visible when two output entries share a destination.
For this file, `types.model` is `Model`. `values.model.id` is
`example#PingOutput`. Its `fields` list contains `message`, with `ty` set
to `str` and `optional` set to `false`. A `null` optional has no value.
Static copies and DDL have no template context.

The [old deck](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/python/src/http/server-override/outputs.json)
selects structures with `binding.type: "model"` and
`filters: [{"kind":"structure"}]`. Keep the ID, `overrides`, path and binding.
Change `custom_structure.ssp` to `custom_structure.askama`.
The [SSP declaration](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/modules/smithplates-plugin/src/test/resources/additional-templates/python/src/http/server-override/custom_structure.ssp)
types `ctx.subject` as a structure. The new binding makes `model` available
directly. Replace `ctx.conventions.className(ctx.subject.id)` with
`class(model.name)`. Put reusable fragments in the same deck:

```sh
cat > views/custom_structure.askama <<'EOF'
# {{ class(model.name) }}
{% for field in model.fields %}{% include "field.txt" %}{% endfor -%}
EOF
echo '# {{ field.name }}: {{ field.ty }}' > views/field.txt
render() {
  smithplates --settings settings.json --output out < model.json
}
render
cat "out/$file"
```

Expected:

```python
# PingOutput
# message: str
```

Change only the include and rerun the same executable:

```sh
echo '# {{ field.name }} optional={{ field.optional }}' > views/field.txt
render
grep -Fx '# message optional=false' "out/$file"
```

This example replaces a Python class with comments. Restore a complete
model implementation before importing that module. To add a file alongside
the model instead, remove `overrides` and use a new `outputPath`, such as
`notes/{{modelName}}.txt`.

## Diagnose a failure

```sh
echo '{% if false %}{{ field.missing }}{% endif %}' > views/field.txt
render
```

The command exits unsuccessfully. Find `field.txt:1:` in stderr for the
unknown field, followed by the include location. A missing include reports
its path. Fix the source and rerun `render`. In CI, check the exit code
before copying anything from `out`. A failure leaves the last successful
output in place.

For optional data, use `if let Some(value)` before printing it. For example,
to inspect the effective `@required` trait on a field, use this fragment:

```text
{% if let Some(node) = field.get_trait("smithy.api#required") %}
# required: {{ node.json }}
{% endif %}
```

`node.get("key")`, `node.as_str()` and `node.as_bool()` return optional
values. Check each result. An arbitrary trait can contain nested objects,
arrays, nulls or numbers; `node.json` preserves the JSON representation.
Template expressions emit plain text. Quote values for the destination
language, for example `json_quote(field.wire)` for a JSON string.
