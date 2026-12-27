# Run the Rust generator

`smithplates` reads one projected Smithy 2.0 JSON AST from stdin. The host
assembles and projects the model. The command writes generated files under
the selected output directory and sends diagnostics to stderr.
Use [`--inspect RELATIVE_PATH`](rust-inspect.md) to print a template context
to stdout without generating files. Omit `--output` and `--openapi` in that mode.

## Prepare the command and settings

Use the [verified binary archive](rust-install.md). Copy `bin/smithplates`
to `tools/smithplates` in your project. For Java Smithy, copy the archive's
`models/` directory to `traits/`. This includes the trait schemas needed
during assembly. Neither the command nor consumer templates require rustup.

<details>
<summary>Build the command from source</summary>

```sh
cd rust
cargo build --locked --release --bin smithplates
```

Copy `target/release/smithplates` to `tools/smithplates` in your project.
For Java Smithy, use `cp -RL` to copy `traits/models/` to `traits/` there.

</details>

Save the **value** of `plugins.smithplates` as `client.json`. Omit both
wrappers. For a service `catalog#Catalog` marked with `@httpService`:

```json
{
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [{
        "services": ["catalog#Catalog"],
        "sourceOutputDir": "src",
        "testOutputDir": "tests"
      }]
    }
  }
}
```

See [configuration](configuration.md) for language and output settings.

## Run directly

From your project directory, pass the projected JSON model, for example
`model.json` from Smithy's `model` plugin:

```sh
./tools/smithplates --settings client.json --output out/client < model.json
```

Look under `out/client/src/`. Relative `--output` paths start at the working
directory. Relative settings paths and external template directories start
at `SMITHY_ROOT_DIR` when set, otherwise at the working directory. Absolute
paths work for both arguments.

## Run with Java Smithy

In `smithy-build.json`, replace the `smithplates` plugin with a named `run`
entry. Keep your model sources and any other required trait imports:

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
```

Look under `out/source/client/src/`. Smithy runs the command inside the
artifact directory. When you omit `--output`, the command uses
`SMITHY_PLUGIN_DIR` relative to `SMITHY_ROOT_DIR`, or the working directory
if the plugin directory is unset. Leave `sendPrelude` at its default of
`false` or set it to `true`. The generator accepts either model.

Give each settings file its own alias, such as `run::client` and
`run::server`. Omit `--plugin client` to run both. Smithy passes each alias
the model for its projection and chooses a separate output directory.
The positional form `["./tools/smithplates", "client.json"]` also works.

## Output and errors

Use a clean directory per build. Artifact paths must be relative and cannot
contain `..`. Use real directories and regular settings files; the command
rejects symbolic links along settings and output paths. On Linux, it uses
`/proc/self/fd` to keep each checked directory open during publication.

The command stages all files before publication. A new output directory
appears in one rename. In an existing directory the command replaces files
and adds new subtrees by atomic rename, preserving unrelated and stale
files. Replacing existing files requires hard link support for rollback.
Avoid concurrent writers and read the result only after a successful exit.

An enabled [migration diff](sql-plugin.md#forward-migrations) may succeed
with no files, for example after a documented drop of the last table.
Otherwise malformed input, missing or invalid settings, a selection that generates no
files, and write failures return a nonzero status. Check stderr and stop the
build before using any existing output.

For OpenAPI staging, use `--openapi` instead of `--settings client.json`.
This writes the transformed Smithy AST to `model.json` in the selected
directory. Load that file in a separate Smithy build to run the OpenAPI
plugin. Other plugins in the first build still receive the original projection.
See the [two-build example](../contributing/rust-openapi.md).
