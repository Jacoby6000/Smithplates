# Move a Smithy build to the Rust generator

Keep the existing build and its generated tree while checking the preview.
Use separate output directories so a failed build cannot replace working
application code. The Scala reference for this guide is `0.12.1`.

## 1. Keep the generation settings

Start with the `plugins.smithplates` value from your current
`smithy-build.json`. For example:

```json
{
  "python": {
    "sql": {
      "sqlite": {"enable": true, "migrationLocation": "db/migrations/sqlite"},
      "postgres": {"enable": true, "migrationLocation": "db/migrations/postgres"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    },
    "http": {
      "server": {"webFramework": "fastapi"},
      "client": {"httpLibrary": "httpx"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

Save this object as `settings.json`. Repeat for each alias or projection
with different settings. Preserve output roots, service selectors, library
choices and package overrides. [Rust hosts](rust-embedding.md) pass this
object to the library directly.

## 2. Replace the JVM plugin

[Unpack the CLI](rust-install.md) into `tools/` and rename the extracted
directory to `tools/smithplates`. Keep the original `smithy-build.json` for
rollback. Copy it to `smithy-build-rust.json`, then:

1. Remove `com.jacoby6000:smithplates-plugin:0.12.1` from `maven.dependencies`.
   Keep unrelated dependencies.
2. Add `tools/smithplates/models` to `imports`. Load the trait definitions once.
3. Replace `plugins.smithplates` with the `run::smithplates` entry below.
   Keeping `smithplates` as the alias preserves the artifact directory.

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["tools/smithplates/models"],
  "plugins": {
    "run::smithplates": {
      "command": ["./tools/smithplates/bin/smithplates", "--settings", "settings.json"]
    }
  }
}
```

Translate any former Smithplates OpenAPI transforms into a
[separate staging build](../contributing/rust-openapi.md). Generate application
code from the original projection before stripping codegen traits.

## 3. Port consumer sources

Move consumer resources from the classpath into a project directory. Set
`python.enableExternalTemplates` to `true`. For an extra server output set
`python.http.server.additionalTemplatesDirectory` to `custom`. Use
`templateDirectory` for a complete replacement. Preserve output IDs and
bindings and convert each SSP expression to a checked Askama expression.
Scala snippets cannot run inside the new generator.
See [Inspect and port a template](rust-inspect.md) for an editable
fixture, field types, includes and diagnostics.

For example, save this as `custom/outputs.json`:

```json
{
  "shared": [{
    "id": "custom.operation-list",
    "artifactKind": "src",
    "template": "operations.txt",
    "binding": {"type": "service"},
    "outputPath": "{{smithyNamespaceDir}}/{{serviceModuleName}}/operations.txt"
  }]
}
```

Put this in `custom/operations.txt`:

```text
{{ service.id }}
{% for op in operations %}{{ op.name }}: {{ function(op.name) }}
{% endfor %}
```

The same command validates expressions and reads edits on every run. Use
`type: "static"` with `filePath` and `copyToPath` for literal bytes, including
text that contains template syntax.

## 4. Compare, test and roll back

From the project root, choose two unused output directories:

```sh
smithy build -c smithy-build.json --plugin smithplates --output build/reference
smithy build -c smithy-build-rust.json --plugin smithplates --output build/candidate
diff -ru build/reference/source/smithplates build/candidate/source/smithplates
```

Apply your usual formatters to both trees before reviewing differences.
Expect the new `operations.txt` if you added it in step 3. Check migrations,
test fixtures, runtime helpers and package imports as well as application
modules. See the [compatibility checks](../contributing/rust-parity.md).

Run the application's tests against the candidate. For the layout above,
add `build/candidate/source/smithplates/src` to `PYTHONPATH` and run
`python -m pytest build/candidate/source/smithplates/tests`. Keep the root
`tests/conftest.py` when copying generated SQL tests. Switch the application's
generated-file sync source only after it passes. Existing output directories
can retain obsolete files, so use a fresh destination for each comparison.

To roll back, restore the reference sync source and the original build,
including its Maven dependency and SSP directories. Restore the matching
generated tree together. Database changes already applied by an application
require their own rollback plan.
