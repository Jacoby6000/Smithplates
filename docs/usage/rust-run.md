# Run the Rust generator

Use the same [installed CLI](rust-install.md) and settings in either build:

| Starting point | Who assembles and projects the model? | Command |
| --- | --- | --- |
| `.smithy` files | [Java Smithy](#run-with-java-smithy) imports the traits, validates the sources and sends JSON to the CLI. | `smithy build` |
| Projected `model.json` | Your host has already done that work. [Pipe the result to the CLI](#run-directly). | `./tools/smithplates` |

The CLI reads **one Smithy 2.0 JSON model on stdin**. It doesn't read
`.smithy` files, resolve Maven dependencies or run Smithy projections.
For the old `0.12.1` Maven plugin, see [migration](rust-migration.md).

## Prepare the command and settings

Run from the project root. Check that `./tools/smithplates --version`
prints `smithplates 0.1.0` for this preview. If you're following the
[tutorial](getting-started.md), keep its settings and commands instead.

<details>
<summary>Alternative: build the CLI from a source checkout</summary>

This option requires a compiler and the [pinned Rust toolchain](../../rust/rust-toolchain.toml).
From the Smithplates repository root:

```sh
cd rust
cargo build --locked --release --bin smithplates
```

Copy `target/release/smithplates` to `tools/smithplates` in your project.
Copy the five files from `traits/models/` in the same checkout's `rust/`
directory to your project's `traits/`. Return to your project root.

</details>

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

This is the [generator settings object](configuration.md), not
`smithy-build.json`. Don't wrap it in `plugins` or `smithplates`.
Imports start with `generated/`. In your application, map `generated/*`
to `src/generated/*` as in the [example tsconfig](../../example/typescript/tsconfig.json).
Configure your bundler or runtime to resolve the same paths.

## Run with Java Smithy

Use Java Smithy CLI `1.71.0`. Put your sources in `model/` and the five
matching IDLs in `traits/`. Save this **`smithy-build.json`** next to
`client.json`. When adapting an existing build, retain its other imports
and dependencies.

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

Smithy 1.71.0 can report `0 artifacts` because the external command writes
the files. Check the exit status and the registry path above.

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

The `smithplates` executable includes all five generators. Use it for
mixed output, custom languages, `--openapi` or [installed providers](configuration.md#installed-providers).
The aggregate doesn't launch the individual executables. Installing the
aggregate CLI provides all five trait models; no standalone provider package
or provider model prerequisite is needed for bundled targets.

For just one target, you can use the corresponding standalone provider
executable from its repository or guarded release package instead. Keep the
language key and only that feature in the settings file. Keep any
language-level options that apply to it. Standalone HTTP providers require
only `Smithplates/smithplates-http-core:v0.1.0` (`smithplates-http-models`
0.1.0); `smithplates-sql-python` and `smithplates-jpa-java` require only
`Smithplates/smithplates-sql-core:v0.1.0` (`smithplates-sql-models` 0.1.0).
Import those model package IDLs in Java Smithy before projection. Standalone
packages do not depend on or install `Smithplates/Smithplates` or the aggregate
executable, and runtime libraries stay separate application prerequisites.
Keep the provider version, model package version/tag and runtime pins aligned.
To upgrade or roll back, replace the provider executable and matching model
package together, regenerate into a fresh directory and compare; generate
only through the guarded release workflow after approval.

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

- A relative `--settings` or template path starts at `SMITHY_ROOT_DIR`,
  otherwise the working directory. An explicit relative `--output` always
  starts at the working directory. Without `--output`, the CLI uses
  `SMITHY_PLUGIN_DIR` (relative to the project root if not absolute), or
  the working directory if unset. See [output paths](configuration.md#output-root).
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
  an empty selection normally fail. A [migration diff](sql-plugin.md#forward-migrations)
  with no files and no warnings can succeed, for example after a documented
  drop of the last table.

The aggregate CLI also accepts these modes with the same stdin:

| Mode | Result |
| --- | --- |
| [`--settings client.json --inspect RELATIVE_PATH`](rust-inspect.md) | Template bindings on stdout, no files. Omit `--output` and `--openapi`. |
| [`--openapi --output stage`](openapi.md) | Transformed `stage/model.json` for a **second** Smithy build. Other plugins in the first build still see the original projection. |
