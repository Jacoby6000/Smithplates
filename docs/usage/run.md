# Run Smithplates as a command

Use Smithy's [`run` plugin](https://smithy.io/2.0/guides/smithy-build-json.html#run-plugin)
to generate files outside the build process. The command reads a projected
Smithy JSON AST from stdin and writes into the artifact directory. It uses
the same settings, validation and generators as the `smithplates` plugin.

## Install the command

From a Smithplates checkout with JDK 17 and `sbtn`:

```sh
sbtn smithplatesPlugin/stageSmithplatesRun
```

Copy `target/smithplates-run/` to your project's `tools/smithplates/`.
Keep the launcher and `lib/` together. The shell launcher needs `java` on
`PATH`. For a standalone executable, see [Native Image](#native-image).

## Configure the build

Move the **value** of `plugins.smithplates` into `smithplates.json` at the
project root. Do not include the `plugins` or `smithplates` wrapper. Example:

```json
{
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [{
        "services": ["example#Catalog"],
        "sourceOutputDir": "src",
        "testOutputDir": "tests"
      }]
    }
  }
}
```

Replace the original plugin entry with `run::client` in `smithy-build.json`.
Keep the imports or dependencies the host needs to assemble your service
and its traits. Here `traits/` contains the Smithy definitions used by the
model, including `smithplates.codegen.http#httpService`.

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::client": {
      "command": ["./tools/smithplates/smithplates-run", "smithplates.json"]
    }
  }
}
```

Run `smithy build --projection source --plugin client --output out`.
Look under `out/source/client/src/`. Use distinct artifact names for multiple
commands. `sendPrelude` can stay at its default of `false`.

- Relative settings paths resolve from `SMITHY_ROOT_DIR`. Without it, the
  command uses the working directory. Use absolute paths for external
  template directories; the working directory is the artifact directory.
- Set `env` on the `run::client` entry to `{"SMITHPLATES_LOG_LEVEL":"INFO"}`
  for per-file Java logging. The default is `WARNING`. The host controls
  whether it displays successful command output.
- Invalid input, generator errors and selections that write **no files**
  return a nonzero exit status. Use a clean output directory for each build.

## Native Image

To run without Java, build a native executable from the staged command.
Use GraalVM 25 with Native Image, a C toolchain and Python 3.10+. Supply a
representative `model.json` from the host's `model` plugin and the settings
you intend to run. From the Smithplates checkout:

```sh
scripts/build-native-run.py --graal-home "$GRAALVM_HOME" \
  /path/to/out/source/model/model.json /path/to/smithplates.json
```

Copy `target/smithplates-run/smithplates-run-native` to the target machine
and change the first command argument to its path. The native command needs
only the executable, the settings file and the host's projected model. Use
bundled templates. Runtime Scala compilation, external SSP templates and
new classpath extensions require the JVM command. Rebuild and verify the
image when changing platforms, plugins, models or generation options.
