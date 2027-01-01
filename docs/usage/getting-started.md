# Set up your first Smithplates project

Choose one local check. Use a separate project for each:

- [HTTP](../tutorials/http.md): call a FastAPI route with a generated HTTPX
  client. Expect `GET /health: 200 ok`.
- [SQLite](../tutorials/sqlite.md): run a generated repository in memory.
  Expect `w1 created, read, renamed and deleted`.

To skip setup and run checked-in code, [try the Petstore](../../example/).

## Check prerequisites

- The **prebuilt preview** runs on [x86-64 Linux with glibc 2.34+](rust-install.md#platform-support).
  Sign in to GitHub to download it. No Rust or checkout required.
- Use a POSIX shell with `curl`, `unzip`, `tar` and GNU coreutils.
  The Java Smithy CLI **1.71.0** download below includes its own JVM.
- Use Python **3.12+** with `venv`, `pip` and access to PyPI. The SQLite
  example needs Python's SQLite **3.35+**.

```sh
uname -sm
getconf GNU_LIBC_VERSION
python3 --version
```

Check for `Linux x86_64`, `glibc 2.34` or newer and Python 3.12 or newer.

## Create the project

Use a fresh parent directory for each tutorial. Stay in `widget-demo/`
in the same shell with the virtual environment active.

```sh
mkdir widget-demo
cd widget-demo
mkdir model
python3 -m venv .venv
. .venv/bin/activate
```

## Install Java Smithy

If `smithy --version` already prints `1.71.0`, skip this step.
Otherwise, download the [1.71.0 Linux archive](https://github.com/smithy-lang/smithy/releases/tag/1.71.0)
into `widget-demo/` and verify it:

```sh
curl -fLO https://github.com/smithy-lang/smithy/releases/download/1.71.0/smithy-cli-linux-x86_64.zip
echo '5bddf40fb64fd0581d85b6bdc51ae67bdc4dff0297b3db92cb800b324fa3b2ea  smithy-cli-linux-x86_64.zip' | sha256sum -c -
```

Continue only if the checksum reports `OK`:

```sh
unzip -q smithy-cli-linux-x86_64.zip
export PATH="$PWD/smithy-cli-linux-x86_64/bin:$PATH"
smithy --version
```

Expect `1.71.0`. In a new shell, return to `widget-demo/`, run
`. .venv/bin/activate` and repeat the `export PATH` command.

## Connect Java Smithy to the CLI

Save **`smithy-build.json`** beside `model/`. Java Smithy reads your model
and the five files in `traits/` that define annotations like `@httpService`
and `@sqlTable`. It passes the result as JSON to Smithplates.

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

Next, [install the preview and its five traits](rust-install.md#verify-and-unpack)
in `widget-demo/`. Continue from the installation check to **HTTP** or
**SQLite**. Don't run `smithy build` yet: the tutorial supplies
`settings.json` and the model.
