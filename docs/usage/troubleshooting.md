# Troubleshoot generation

Check the exit status before using generated files. A successful Smithy
build with [zero artifacts](#the-build-reports-zero-artifacts) differs
from a CLI failure with [No files generated](#no-files-generated).
An earlier build's files can still be on disk.

## No files generated

With the [WidgetApi model](../tutorials/http.md#author-an-http-model)
and the [Fetch settings in `client.json`](rust-run.md#prepare-the-command-and-settings),
`"services": ["example.api#Widgets"]` selects a service that doesn't exist.
The CLI prints this warning:

```text
smithplates: warning: typescript.http.outputs[0]: no @httpService matches filter; available services: example.api#WidgetApi
```

If nothing else generates files, the command exits with status 1. After
the output path, look for `No files generated; check selected services and targets`.

1. Open `client.json`. `typescript.http.outputs[0]` means the **first**
   output entry. Replace its `services` field with the full ID from the
   warning: `"services": ["example.api#WidgetApi"]`.
2. From the project root, rerun with the same [projected `model.json`](rust-run.md#run-directly)
   and a new output directory:

   ```sh
   ./tools/smithplates --settings client.json --output fixed < model.json
   ls fixed/src/generated/example/api/widgetApi/client/clientRegistry.ts
   ```

Expect exit status 0 and the registry path. If another entry generated
files, the first run can succeed **with the warning**; check each target.
An empty `services` array selects **all** services. If the ID is missing
from the list, check the projection and `@httpService`. Also check
[first-tag and target filters](configuration.md#service-filter-behavior).

## Smithy cannot resolve a trait

Check `imports` in [the host build](rust-run.md#run-with-java-smithy).
Load the [matching preview traits](rust-install.md#verify-and-unpack) once,
before projection. For a standalone executable, import its
[feature model package](rust-install.md#standalone-provider-packages) instead.

## The build reports zero artifacts

First check the exit status. A successful external command can write
files even when Smithy reports zero artifacts. In the tutorials, run:

```sh
find build/smithy/source/smithplates -type f
```

Using `run::client`? Look under `source/client/` instead. An explicit
`--output` also changes the [output root](configuration.md#output-root).
If only the [migration delta](sql/migrations.md#forward-migrations) is
missing, check whether the two schemas are identical.

## Settings or templates fail

- **Unknown setting:** the CLI takes the language object directly. Remove
  the enclosing `plugins` and `smithplates` keys. Check [field names](configuration.md).
- **`missing codegen output deck`:** resolve the template directory from the project
  root. Check the [deck and file layout](custom-templates.md).
- **Unknown field or wrong type:** [inspect the planned file](rust-inspect.md).
  Even branches that won't run must type-check.
- **Two files claim the same path:** check for overlapping service filters
  or conflicting output entries. To replace a bundled file, declare an
  override using its ID.

## The application runs old code or cannot import a module

Rebuild into a [fresh directory](regeneration.md). In Python, add the
**parent** of `generated/` to `PYTHONPATH`. Check which package you loaded
with `python -c 'import generated; print(list(generated.__path__))'`.
For a missing driver, reactivate the virtual environment where you installed it.
For TypeScript, check the [compiler and runtime aliases](typescript.md).

## SQLite reports a missing table

Check the database path and working directory. Each `:memory:` connection
starts empty. In the [SQLite tutorial](../tutorials/sqlite.md), run the
initial migration and the queries on the same connection.

For existing data, check [migration history](sql/migrations.md#check-history-and-recover-from-failure).
The default runner ignores extra SQL files. **Don't replay the initial
snapshot** or delete history. Use the [reviewed upgrade](sql/migrations.md#forward-migrations)
for the deployed schema.
