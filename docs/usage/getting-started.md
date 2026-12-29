# Getting started

Set up one Python project for either a [FastAPI health check](../tutorials/http.md)
or a [SQLite repository](../tutorials/sqlite.md). Both run locally without
a server or a database installation.

Java Smithy reads your `.smithy` files and passes JSON to the prebuilt
Smithplates CLI. You don't need Rust or a Smithplates checkout. For a build
pinned to **Scala 0.12.1**, use the [historical setup](../tutorials/scala.md#1-use-the-released-plugin)
instead.

## Check prerequisites

Use a POSIX shell on [x86-64 Linux with glibc](rust-install.md#platform-support).
You'll need a GitHub account to download the preview and Python 3.12+
with `venv`, `pip` and access to PyPI or a populated cache.

Install [Java Smithy CLI 1.71.0](https://github.com/smithy-lang/smithy/releases/tag/1.71.0).
The [installation guide](https://smithy.io/2.0/guides/smithy-cli/cli_installation.html)
tracks the latest release. Use `1.71.0` in both the download and signature
verification URLs.

```sh
smithy --version
python3 --version
```

Check for `1.71.0` and Python 3.12 or newer.

## Create the project

Start in a fresh directory for each tutorial. Stay in this shell with the
virtual environment active.

```sh
mkdir widget-demo
cd widget-demo
mkdir model
python3 -m venv .venv
. .venv/bin/activate
```

## Connect Java Smithy to the CLI

[Verify and unpack the preview](rust-install.md#verify-and-unpack) in
`widget-demo`. Return here once `./tools/smithplates --version` reports
`smithplates 0.1.0` and `traits/` contains five `.smithy` files.

Save `smithy-build.json` in the project root. Smithy loads your `model/`
and the imported traits, then runs `./tools/smithplates` with the settings
you'll write in the tutorial.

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

## Choose a tutorial

- [HTTP](../tutorials/http.md): implement `GET /health` and check for `200 ok`.
- [SQLite](../tutorials/sqlite.md): create, read, rename and delete a widget.

Each tutorial supplies its own `settings.json`, model and build command.
For setup errors, see [troubleshooting](troubleshooting.md).
