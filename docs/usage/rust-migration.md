# Move a Smithy build to the Rust generator

Use this guide if `smithy-build.json` depends on
`com.jacoby6000:smithplates-plugin:0.12.1`. That [historical release](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
runs Scala inside Java Smithy. The Rust preview (`0.1.0`) runs as a
separate command. **Don't change the Maven version to `0.1.0`.**

Keep the original build, templates, generated tree and deployed database
schema available for rollback. Compare both generators at the same model
revision before changing what your application imports.

## 1. Keep the generation settings

Copy **only the value** of `plugins.smithplates` into `settings.json`.
Keep your service filters, output directories, package overrides and
library choices. Use one settings file per distinct configuration.

For example, find this **fragment of the old `plugins` object**:

```json
{
  "smithplates": {
    "python": {
      "http": {
        "server": {"webFramework": "fastapi"},
        "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
      }
    }
  }
}
```

Save the inner object as the complete **`settings.json`**:

```json
{
  "python": {
    "http": {
      "server": {"webFramework": "fastapi"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

Check [current options and defaults](configuration.md). The `smithplates.`
prefix in diagnostic paths doesn't belong in the settings file.

## 2. Replace the JVM plugin

[Install the preview](rust-install.md#verify-and-unpack) in your project.
Run Java Smithy CLI `1.71.0` with the [full JDK 17 launcher](../tutorials/scala.md#1-use-the-released-plugin)
for both builds. The historical Scala plugin needs `sun.misc.Unsafe`, which
the bundled Linux runtime lacks. Copy `smithy-build.json` to
`smithy-build-rust.json` and edit **only the copy**:

1. Remove the Smithplates Maven dependency. Keep other dependencies,
   sources, imports and projection settings.
2. Add `traits` to `imports`. Import the five matching definitions once,
   not alongside the Scala plugin's definitions.
3. Replace `smithplates` with `run::smithplates`. Reusing the alias keeps
   the same artifact subdirectory. For other aliases, use `run::` followed
   by the old alias and pass its own settings file.

A complete **`smithy-build-rust.json`** for the example:

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::smithplates": {
      "command": ["./tools/smithplates", "--settings", "settings.json"]
    }
  }
}
```

Java Smithy assembles and projects the model, then sends the JSON to the
command. Don't pass `--output` in the command array. Replace former
Smithplates OpenAPI transforms with a [separate staging build](openapi.md).
Generate application code **before** stripping codegen traits.

## 3. Port consumer sources

Skip template porting for bundled output. The Rust generator doesn't execute
Scala or load user resources from the JVM classpath.

| Previous customization | Preview equivalent |
| --- | --- |
| Added or overridden files | Move the deck into the project. Set `enableExternalTemplates: true` on the language and `additionalTemplatesDirectory` on `sql`, `http.server` or `http.client`. |
| Replaced the entire output set | Use `templateDirectory` at the same scope. Check [replacement requirements](configuration.md#templatedirectory-full-deck-replacement). |
| Consumer `.ssp` expressions | Keep output IDs and bindings. Rewrite the source in the [checked Askama subset](rust-custom-templates.md) and update `template` to the new `.askama`, `.j2` or `.txt` filename. Bundled `.ssp` names are renderer identifiers only. |
| Literal assets | Use a [static entry](template-reference.md#output-objects) with `filePath` and `copyToPath`, including for binary data. |

[Inspect a planned file](rust-inspect.md) to see its available fields.
Check [authentication restrictions](http-plugin.md#authentication) before
overriding HTTP outputs.

## 4. Compare, test and roll back

From the project root, choose two unused directories. These commands
assume the `source` projection and `smithplates` alias. Stop if either
build fails.

```sh
smithy build -c smithy-build.json --projection source --plugin smithplates --output build/reference
smithy build -c smithy-build-rust.json --projection source --plugin smithplates --output build/candidate
diff -ru build/reference/source/smithplates build/candidate/source/smithplates
```

No diff means the trees match. With the [tutorial HTTP model](../tutorials/http.md#author-an-http-model)
and the server settings above, both builds wrote 18 files. Three differed
before formatting: `model_validation.py`, `operation_bindings.py` and
`smithplates/codegen/http/bindings.py`. See [Python HTTP typing changes](../contributing/rust-parity.md#python-http-typing-changes).

Apply the same formatters to both trees and review each remaining
difference. Repeat for every projection and alias.

- **Python HTTP:** check [model imports](http-plugin.md#python-model-imports),
  especially `__name__`, `__file__` and `__path__`. Retest client response
  decoding, headers and repeated query parameters.
- **Python SQL:** expect [UUID objects](sql-plugin.md#python-uuid-values)
  rather than strings for UUID columns and their references. Review
  stored values, foreign key types and the [time zone of old PostgreSQL timestamps](sql-plugin.md#choose-a-column-type).
  For a [forward diff](sql-plugin.md#forward-migrations),
  choose `baselineStorage` for the **deployed** schema. Don't replace an
  applied initial migration or switch history formats in place.
- **Application:** run your tests against the candidate, not the installed
  reference. For this example put `build/candidate/source/smithplates/src`
  first on `PYTHONPATH`. Include runtime helpers, migrations and the root
  `tests/conftest.py` when copying generated SQL tests.

Switch to a fresh copy of the candidate only after the checks pass.
To roll back, restore the original build, Maven dependency, templates and
matching generated tree together. Restoring code doesn't reverse database
changes. Plan and test database recovery separately before applying SQL.

### Python example: keep string IDs on the wire

The original Petstore fails during startup because its seed code passes
a SQLite string to `create_category_record`. The generated repository
requires `uuid.UUID`. Update seeders as well as request handlers:

```python
from uuid import UUID

category = await repositories.categories.create_category_record(
    name="Dogs", store_id=UUID(store_id)
)
category_id = str(category.id)
```

Parse UUID keys before lookups and writes. Convert returned UUIDs to
strings for string-valued API fields, including nested records. Preserve
`None` for a missing owner. Check existing data before deployment: the old
Petstore used `""` for an absent owner, so the new adapter converts that
specific value to SQL `NULL`. An empty ID in a new request is invalid.
Petstore returns 404 for malformed lookup IDs and 422 for malformed
category or owner references on writes. Choose responses that fit your API.

The [Petstore rehearsal](../contributing/rust-upgrade.md) tested the
Linux preview from [CI run 52470082641](https://github.com/Jacoby6000/Smithplates/actions/runs/52470082641)
at `32193fa1` (archive SHA-256
`422a50cc0527051161c65d48170a4bf70be85d1e4efa2341e5bd303adc12019c`).
The adapted candidate passed 18 tests. After both success and a forced
failure, the original build reproduced all 107 files and passed 15 tests.
This covers SQLite execution and generated PostgreSQL files only.
