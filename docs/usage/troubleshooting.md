# Troubleshoot generation

Start with the first failing step. Java Smithy assembles the model,
Smithplates writes files, and your application imports them. A successful
build only confirms the first two steps.

## Smithy cannot resolve a trait

For the preview, check that `imports` includes `traits` and that `traits/`
contains the five `.smithy` files from the [matching archive](rust-install.md).
Load them once. If you also load the historical Maven plugin, it supplies
its own definitions. [Choose one setup](README.md).

If the Scala plugin fails with `sun.misc.Unsafe`, use the
[full JDK launcher](../tutorials/scala.md). The bundled Linux runtime
doesn't include that class.

## The build reports zero artifacts

First check the exit status. A successful external command can write
files even when Smithy reports zero artifacts. In the tutorials, run:

```sh
find build/smithy/source/smithplates -type f
```

Using `run::client`? Look under `source/client/` instead. An explicit
`--output` also changes the [output root](configuration.md#output-root).
For `No files generated`, compare your [service filters](configuration.md#output-entry-fields)
with the full shape IDs in the projected model. If only the migration
delta is missing, check whether the two schemas are identical.

## Settings or templates fail

- **Unknown setting:** the CLI takes the language object directly. Remove
  the enclosing `plugins` and `smithplates` keys. Check [field names](configuration.md).
- **Missing `outputs.json`:** resolve the template directory from the project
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

Check the database path and working directory first. In the [SQLite
tutorial](../tutorials/sqlite.md), run the initial migration before the
first query. For later SQL files, check [migration ordering](sql/migrations.md).
Keep the history of applied migrations intact.
