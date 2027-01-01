# Run the Smithplates CLI

Use the same [installed CLI](rust-install.md) and settings in either build:

| Starting point | Who assembles and projects the model? | Command |
| --- | --- | --- |
| `.smithy` files | [Java Smithy](#run-with-java-smithy) imports the traits, validates the sources and sends JSON to the CLI. | `smithy build` |
| Projected `model.json` | Your host has already done that work. [Pipe the result to the CLI](#run-directly). | `./tools/smithplates` |

The CLI reads **one Smithy 2.0 JSON model on stdin**. It doesn't read
`.smithy` files, resolve Maven dependencies or run Smithy projections.
Run these examples from the project root. Use a new `out/` directory:
the CLI [doesn't remove obsolete files](#output-and-errors).

## Prepare the command and settings

For a TypeScript Fetch client, save this complete **`client.json`**.
It selects the [tutorial's HTTP service](../tutorials/http.md#author-an-http-model).
For your own model, substitute the full ID of your `@httpService`.

```json
{
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [{
        "services": ["example.api#WidgetApi"],
        "sourceOutputDir": "src/generated",
        "testOutputDir": "tests"
      }]
    }
  }
}
```

Keep [settings](configuration.md) separate from `smithy-build.json`.
After generation, [map `generated/*` in the compiler and runtime](typescript.md#resolve-generated-imports).

## Run with Java Smithy

Use [Java Smithy](getting-started.md#check-prerequisites), your sources in
`model/` and the [installed traits](rust-install.md) in `traits/`. Save this
**`smithy-build.json`** next to `client.json`. Retain any other imports
and dependencies your build needs.

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::client": {
      "command": ["./tools/smithplates", "--settings", "client.json"]
    }
  }
}
```

```sh
smithy build --projection source --plugin client --output out
ls out/source/client/src/generated/example/api/widgetApi/client/clientRegistry.ts
```

`source` is the projection and `client` is the alias after `run::`. Smithy
launches the command in the alias's artifact directory. **Omit `--output`
from the command array** so Smithy controls that directory. The CLI accepts
both the default `sendPrelude: false` and `true`.

Smithy can report `0 artifacts` because the external command writes the
files. Check the exit status and the registry path above. For
`No files generated`, [correct the service ID](troubleshooting.md#no-files-generated).

For two configurations, add another alias such as `run::server` with its
own settings file. Omit `--plugin client` to run both in separate directories.
The positional command array `["./tools/smithplates", "client.json"]` also works.

## Run directly

With the same projection saved as `model.json` in the project root, run:

```sh
./tools/smithplates --settings client.json --output out/client < model.json
ls out/client/src/generated/example/api/widgetApi/client/clientRegistry.ts
```

To get the JSON from the Java build above, add `"model": {}` as a sibling
of `"run::client"` inside `plugins` (a **JSON fragment**). Then run:

```sh
smithy build --projection source --plugin model --output out
./tools/smithplates --settings client.json --output out/direct \
  < out/source/model/model.json
```

If you also ran `run::client`, `diff -ru out/source/client out/direct`
should print nothing. Use fresh destinations for this comparison.

## Run one generator

The `smithplates` executable includes all five generators. It doesn't
launch the executables below. Use it for mixed output, custom languages,
`--openapi` or [host-supplied provider results](configuration.md#installed-providers).

To run one executable independently, [install its matching model package](rust-install.md#standalone-provider-packages).
Keep the language key and its options, but only the feature in this table.

| Executable and source | Settings |
| --- | --- |
| [smithplates-http-python](https://github.com/Smithplates/smithplates-http-python) | `python.http` (server, client or both) |
| [smithplates-http-typescript](https://github.com/Smithplates/smithplates-http-typescript) | `typescript.http` |
| [smithplates-http-rust](https://github.com/Smithplates/smithplates-http-rust) | `rust.http` |
| [smithplates-sql-python](https://github.com/Smithplates/smithplates-sql-python) | `python.sql` |
| [smithplates-jpa-java](https://github.com/Smithplates/smithplates-jpa-java) | `java.sql` |

For example, with the TypeScript executable on `PATH`, use the same
`client.json` and `model.json` that produced [`out/client`](#run-directly):

```sh
smithplates-http-typescript --settings client.json --output out/ts < model.json
diff -ru out/client out/ts
```

With matching generator revisions, expect no differences. Don't merge
independent output directories by hand: the aggregate checks for conflicts
across targets before writing.

## Output and errors

- Resolve settings and generated files against their [respective roots](configuration.md#output-root).
- Use regular settings files and real directories. The CLI rejects
  symlinks along settings and output paths. On Linux, it holds directories
  open through `/proc/self/fd`. Generated paths must be relative, without `..`.
- Prefer a new output directory on each build. The CLI stages all files
  before publishing a new tree in one rename. In an existing tree it
  replaces individual files and adds subtrees by rename. **Obsolete and
  unrelated files remain.** Replacements require hard links for rollback.
  Avoid concurrent readers and writers. If rollback fails, stderr names
  the recovery directory.
- Check the exit status before using any files. Errors and warnings go to
  stderr. Invalid JSON, bad settings, failed rendering, write errors and
  [empty selections](troubleshooting.md#no-files-generated) normally fail.
  A [migration diff](sql-plugin.md#forward-migrations)
  with no files and no warnings can succeed, for example after a documented
  drop of the last table.

The aggregate CLI also accepts these modes with the same stdin:

| Mode | Result |
| --- | --- |
| [`--settings client.json --inspect RELATIVE_PATH`](rust-inspect.md) | Template bindings on stdout, no files. Omit `--output` and `--openapi`. |
| [`--openapi --output stage`](openapi.md) | Transformed `stage/model.json` for a **second** Smithy build. Other plugins in the first build still see the original projection. |
