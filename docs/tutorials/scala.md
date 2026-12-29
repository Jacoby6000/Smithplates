# Historical Scala plugin setup

## 1. Use the released plugin

Use this setup only for **Scala 0.12.1**. For new projects, use the
[prebuilt CLI](../usage/getting-started.md). Don't install both in one project.

Use a full JDK 17 and the extracted [Java Smithy CLI 1.71.0](https://github.com/smithy-lang/smithy/releases/tag/1.71.0).
The Linux archive's bundled runtime lacks `sun.misc.Unsafe`, which Scala
uses at startup. Setting `JAVA_HOME` alone won't change its launcher.

For a tutorial, [create the project](../usage/getting-started.md#create-the-project)
with Python 3.12+, `venv` and `pip`, then return here. Skip the preview
archive, `tools/`, `traits/` and `settings.json`.

In your project root, put the JDK's `java` on `PATH`. Set `SMITHY_HOME`
to the absolute path of the extracted `smithy-cli-linux-x86_64` directory
containing `lib/`. Run Smithy with those JARs and the full JDK:

```sh
java -version
export SMITHY_HOME
mkdir .smithy-bin
cat > .smithy-bin/smithy <<'SH'
#!/bin/sh
exec java -cp "${SMITHY_HOME:?Set SMITHY_HOME}/lib/*" software.amazon.smithy.cli.SmithyCli "$@"
SH
chmod +x .smithy-bin/smithy
export PATH="$PWD/.smithy-bin:$PATH"
smithy --version
```

Check for Java 17 and Smithy `1.71.0`. Stay in this shell.
Save `smithy-build.json` in the project root. Smithy resolves the plugin
and traits from Maven Central or its local cache.

```json
{
  "version": "1.0",
  "sources": ["model"],
  "maven": {
    "dependencies": ["com.jacoby6000:smithplates-plugin:0.12.1"],
    "repositories": [{"url": "https://repo.maven.apache.org/maven2"}]
  },
  "plugins": {
    "smithplates": {}
  }
}
```

## 2. Supply the settings inline

Choose [HTTP](http.md#configure-http-generation) or [SQLite](sqlite.md#configure-sql-generation).
Install the Python packages. Instead of creating `settings.json`, replace
**only** the empty `{}` after `"smithplates":` with the complete settings
object, including its braces. Follow the remaining model, build and Python steps.

See the [0.12.1 guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
for other settings or [migrate to the CLI](../usage/rust-migration.md).
