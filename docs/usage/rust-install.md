# Install the Smithplates CLI

The preview targets x86-64 Linux with glibc. The CLI reads a projected
Smithy 2.0 JSON model from standard input and writes generated files under
`--output`. Generation works offline, including on the first run and after
edits to external templates. It needs no Rust installation, JVM or checkout.

## Platform support

| Host | Rust target | Packaged CLI |
| --- | --- | --- |
| Linux x86-64, glibc | `x86_64-unknown-linux-gnu` | Preview |
| Linux ARM64, glibc | `aarch64-unknown-linux-gnu` | Dry run only |
| macOS Intel | `x86_64-apple-darwin` | Dry run only |
| macOS Apple silicon | `aarch64-apple-darwin` | Dry run only |
| Windows x64, MSVC | `x86_64-pc-windows-msvc` | Dry run only |

Match the OS, CPU and ABI exactly. If your target is absent from
`plugins[0].targets`, stop with `unsupported manifest target: <target>`.
For example, Linux musl cannot use the glibc entry. The
[native dry runs](../contributing/rust-distribution.md#native-package-dry-runs)
do not provide downloads.

## Verify and unpack

For a preview, open **Actions → Rust generator** on GitHub. Choose a
successful build of a revision you trust. Check the repository and commit
before running any binary, especially on pull requests. Sign in and download
`smithplates-linux-x86_64-<commit SHA>` under **Artifacts**. Extract the ZIP.
Compare the SHA-256 with the digest in the build's verification log.
For version `0.1.0` on x86-64 Linux with glibc, run in the extracted directory:

```sh
dist=smithplates-0.1.0-x86_64-unknown-linux-gnu
sha256sum -c "$dist.tar.gz.sha256"
tar -xzf "$dist.tar.gz"
export PATH="$PWD/$dist/bin:$PATH"
smithplates --version
```

The executable contains the default templates, output definitions and
language settings. You can move `bin/smithplates` to any directory on your
search path. Keep the license and dependency notices with redistributed
copies. The CLI uses the system dynamic loader, glibc, `libgcc_s` and
`/proc/self/fd`. Use a build compatible with your system libraries.

## Verify standalone files

The **Rust distribution** dry run also stages six files beside the archives.
Download `smithplates-X.Y.Z-linux-x86_64-<commit SHA>` from a trusted run
and extract the Actions ZIP into an empty directory. You can use the CLI
and five IDLs without unpacking either tarball.

Compare `sha256sum smithplates-assets.json` with the digest in **Verify
standalone assets and record the inventory digest** for the reviewed commit.
The inventory records `version`, `target` and an `assets` object keyed by
filename. For each file, check `size` in bytes and the lowercase hexadecimal
`sha256` before use. A matching inventory from an untrusted source cannot
authenticate the files.

To check all six with Python 3.11+ and a trusted copy of the
[verifier](../../scripts/rust-dist/assets.py), run from the extracted directory:

```sh
python3 /path/to/assets.py . 0.1.0 x86_64-unknown-linux-gnu
```

After verification, restore the execute bit lost in the Actions ZIP and
put the IDLs in a separate import directory:

```sh
install -Dm755 smithplates-x86_64-unknown-linux-gnu bin/smithplates
mkdir models
cp smithplates.codegen.http.client-bindings.smithy \
   smithplates.codegen.http.model-policies.smithy \
   smithplates.codegen.http.smithy \
   smithplates.codegen.sql.service.smithy \
   smithplates.codegen.sql.smithy models/
export PATH="$PWD/bin:$PATH"
smithplates --version
```

Use `"imports": ["models"]` in the example below. For redistribution,
include the license and dependency notices from the matching Linux archive.

### Inspect the dry-run manifest

`rusty-smithy.json` describes the same six files. Compare its SHA-256 with
the reviewed run and [verify the manifest](../contributing/rust-distribution.md#executable-manifest)
before use. Each entry has an `asset` filename and `sha256`. Byte sizes
are in `smithplates-assets.json`. Import all five `models` before projection.

For discovery, `languages` lists the bundled outputs: `java` (JPA entities),
`python` (SQL, HTTP servers and clients), `rust` and `typescript` (HTTP clients).
`keywords` lists `http`, `jpa` and `sql`. `documentation` links to the
[usage guides](README.md). Use `plugins[0].targets` to check host support.

The `smithplates` plugin uses `smithy-run-v1`. Select the executable for
`x86_64-unknown-linux-gnu` and run it from an empty output directory with
these arguments:

```json
["--settings", "{settings}", "--output", "{output}"]
```

Replace each placeholder with one absolute path: the unwrapped settings
file and the output directory, respectively. Pass the arguments directly
without a shell. Set `SMITHY_ROOT_DIR` to the project directory for relative
template paths and supply the projected JSON on stdin. Check the exit status
and read diagnostics on stderr. The manifest grants no permission to run code.

## Generate a client

If you already have a projected `model.json`, skip assembly. Otherwise,
import the unpacked `models/` directory into your Smithy build so the
assembler can resolve Smithplates traits. For example, from the directory
where you unpacked the archive, use this `smithy-build.json` with application
sources in `model/`:

```json
{
  "version": "1.0",
  "imports": ["smithplates-0.1.0-x86_64-unknown-linux-gnu/models"],
  "sources": ["model"],
  "plugins": {"model": {}}
}
```

Run `smithy build --plugin model -c smithy-build.json` with your Smithy CLI.
The default projection writes `build/smithy/source/model/model.json`.
Assembly and any downloads it requires are separate from generation.

Save the value of `plugins.smithplates` as `settings.json`, omitting the
outer `plugins` and `smithplates` keys. For a TypeScript Fetch client for
the model's `@httpService` services:

```json
{
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}]
    }
  }
}
```

```sh
smithplates --settings settings.json --output generated \
  < build/smithy/source/model/model.json
```

Look under `generated/src/`. Relative settings and template paths start at
`SMITHY_ROOT_DIR` if set, otherwise at the working directory. An explicit
`--output` is relative to the working directory. Use regular files and
directories for settings and output; the CLI rejects symbolic links there.
See [Run the Rust generator](rust-run.md) for projection and plugin options.

## Add a source template

External `.txt` templates use a checked subset of Askama. In the example
settings, set `typescript.enableExternalTemplates` to `true` and
`typescript.http.client.additionalTemplatesDirectory` to `"custom"`.
Create `custom/outputs.json`:

```json
{
  "shared": [{
    "id": "summary",
    "artifactKind": "src",
    "template": "summary.txt",
    "binding": {"type": "service"},
    "outputPath": "{{serviceName}}.txt"
  }]
}
```

Save `API {{ service.id }}` in `custom/summary.txt` and rerun the command.
A service named `Inventory` produces `generated/src/Inventory.txt`.
Edit the template or an included file and run it again. The CLI checks the
sources in memory, including inactive branches. There is no persistent
template cache to clear. A template error leaves the previous output in
place; check the exit status.

## Embed the generator

Use the `smithplates-0.1.0-src.tar.gz` workspace for Rust applications.
It contains the generator and traits crates, the lockfile, the pinned
toolchain configuration and the generator's resources. Keep both crates
together. The archive excludes third-party crate sources.

```sh
sha256sum -c smithplates-0.1.0-src.tar.gz.sha256
tar -xzf smithplates-0.1.0-src.tar.gz
cd smithplates-0.1.0-src
cargo build --release --locked
cargo run --release --locked -p smithplates --example embed
```

Use `--frozen` for an offline build after fetching the locked dependencies
and installing the pinned toolchain. For an application beside the extracted
workspace, add these entries to its `Cargo.toml`:

```toml
[dependencies]
smithplates = { path = "../smithplates-0.1.0-src/generator" }
smithplates-traits = { path = "../smithplates-0.1.0-src/traits" }
serde_json = { version = "1", features = ["preserve_order", "arbitrary_precision"] }
```

Register `smithplates_traits::MODELS` with your assembler as imports.
Pass the projected model and unwrapped settings as `&serde_json::Value`
and the project root as `&Path` to `smithplates::generate`. On success,
inspect `warnings` and publish `artifacts` (relative paths to bytes).
The embedding application controls its own dependency lockfile and writes.
See [Embed the generator in Rust](rust-embedding.md) for reusable settings
and publication callbacks.

## Build and verify distributions

From a checkout, use the pinned Rust toolchain,
Python 3.11.4 or newer, and a native x86-64 Linux GNU build environment:

```sh
python3 scripts/rust-dist/package.py --verify
```

The packager writes both archives, their SHA-256 files, the standalone
files and `smithplates-assets.json` to `rust/target/dist/`. It builds
the executable from the unpacked source
archive. The first build may fetch dependencies. `--verify` requires
Bubblewrap (`bwrap`, user namespaces enabled). Before publishing it:

1. Checks that the source includes the output decks and their static
   resources. It rebuilds offline in a fresh directory, runs the embedding
   example and compares both archives byte for byte. It checks the unpacked
   file lists and contents against the packaging inputs. Both inventories
   must match, and all six standalone files must match the archived bytes.
   The verifier must reject missing and modified files.
2. Builds a separate Rust application offline with path dependencies on
   the unpacked generator and traits crates. The application has its own
   workspace and target directory. It starts with a copy of the source
   lockfile and uses the local dependency cache.
3. Requires matching CLI, generator and traits versions. It compares the
   shipped `models/` files with every IDL string embedded in the traits crate.
4. Runs the standalone CLI, unpacked CLI and Rust application separately
   with the same model, settings and templates. Each runs without network,
   checkout or compiler access, starting with an empty home. The test
   compares every generated path and byte, including a binary file, on
   first use, repeat runs, include edits and recovery after a template
   error. It also checks the CLI diagnostic and preserves the last good
   output on failure.

Omit `--verify` to package once. For byte comparisons, use identical source
files, target, Rust toolchain, system linker and compression tools.
