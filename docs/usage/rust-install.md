# Install the Smithplates CLI

On **x86-64 Linux with glibc**, install the prebuilt preview in your project.
You need no compiler, Rust, JVM or Smithplates checkout to run the binary.
The [tutorial](getting-started.md) also uses Java Smithy to turn `.smithy`
sources into the projected JSON that the binary reads.

This is the **unreleased Rust generator**, currently `0.1.0`. Pin the build
commit as well as the version. The [historical Maven plugin `0.12.1`](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
is a different installation. Don't combine its traits with these files.

## Platform support

Run these checks on the machine that will run the CLI:

```sh
uname -sm
getconf GNU_LIBC_VERSION
```

Expect `Linux x86_64` and `glibc` followed by a version. The binary needs
a compatible dynamic loader, glibc, `libgcc_s` and `/proc/self/fd`. Don't
use this archive on musl (including standard Alpine Linux).

| Host | Target | Available package |
| --- | --- | --- |
| Linux x86-64, glibc | `x86_64-unknown-linux-gnu` | CI preview archive |
| Linux ARM64, glibc | `aarch64-unknown-linux-gnu` | Native test only |
| macOS Intel | `x86_64-apple-darwin` | Native test only |
| macOS Apple silicon | `aarch64-apple-darwin` | Native test only |
| Windows x64, MSVC | `x86_64-pc-windows-msvc` | Native test only |

[Native package tests](../contributing/rust-distribution.md#native-package-dry-runs)
on the other hosts don't provide downloads.

## Verify and unpack

1. Sign in to GitHub and open [Actions → Rust generator](https://github.com/Jacoby6000/Smithplates/actions/workflows/rust-generator.yml).
   Choose a successful run for a commit you trust. Verify the repository,
   branch and full commit SHA before using its code. Prefer a reviewed
   `main` build over an unfamiliar pull request.
2. Under **Artifacts**, download `smithplates-linux-x86_64-<commit SHA>`.
   Extract the ZIP into a new `download/` directory in your project. You
   need the **`-gnu.tar.gz`** archive and its `.sha256` file, not `-src.tar.gz`.
3. In the run's **verify** job, open **Verify installation, template edits
   and all projections offline**. Find the digest beside the Linux archive's
   filename. From your **project root**, run:

```sh
dist=smithplates-0.1.0-x86_64-unknown-linux-gnu
sha256sum "download/$dist.tar.gz"
(cd download && sha256sum -c "$dist.tar.gz.sha256")
```

The first digest must match the log, **not** the ZIP digest. The second
check must print `smithplates-0.1.0-x86_64-unknown-linux-gnu.tar.gz: OK`.
Stop if either check fails. A checksum bundled with an untrusted download
doesn't establish its origin.

In the same shell, start with unused `tools/smithplates` and `traits/`
paths. These commands install the executable and all five matching Smithy
trait definitions (IDLs):

```sh
tar -xzf "download/$dist.tar.gz" -C download
install -Dm755 "download/$dist/bin/smithplates" tools/smithplates
cp -R "download/$dist/models" traits
./tools/smithplates --version
ls traits/
```

Expect `smithplates 0.1.0` and these files directly under `traits/`:

```text
smithplates.codegen.http.client-bindings.smithy
smithplates.codegen.http.model-policies.smithy
smithplates.codegen.http.smithy
smithplates.codegen.sql.service.smithy
smithplates.codegen.sql.smithy
```

Replace the executable and IDLs together on upgrade. Keep `LICENSE` and
`licenses/` from the archive when redistributing the binary.

If another guide uses `smithplates` without the `./tools/` prefix, run
`export PATH="$PWD/tools:$PATH"` from the project root for this shell.

## Generate a client

- **Starting with Smithy files?** Continue with the [tutorial](getting-started.md)
  or [configure Java Smithy](rust-run.md#run-with-java-smithy). Import
  `traits/` once, before projection.
- **Already have projected Smithy 2.0 JSON?** [Run directly](rust-run.md#run-directly).
  The binary includes the bundled templates and settings. Generation works
  offline, including the first run. Assembly and dependency downloads are
  separate host tasks.

## Add a source template

Follow the [custom output example](custom-templates.md) to add a file.
The CLI checks external sources and includes in memory on every run,
including inactive branches. No compiler or cache reset is needed.

## Verify standalone files

**Alternative for distribution testing only.** The separate
[Rust distribution](https://github.com/Jacoby6000/Smithplates/actions/workflows/rust-distribution.yml)
dry run also uploads a raw binary, five IDLs, an inventory and a manifest.
These loose files aren't in the **Rust generator** ZIP above.

Extract `smithplates-0.1.0-linux-x86_64-<commit SHA>` from a trusted
distribution run into an empty directory. In that directory, compare
`sha256sum smithplates-assets.json` with **Verify standalone assets and
record the inventory digest** in the same run. Stop on a mismatch.

Save a trusted copy of [assets.py](../../scripts/rust-dist/assets.py)
from that commit beside the inventory. With Python 3.11+, check the
version, target, six filenames, byte sizes and SHA-256 digests:

```sh
python3 assets.py . 0.1.0 x86_64-unknown-linux-gnu
```

Only after `Standalone CLI and five IDLs verified.`, return to your project
root. If you extracted the ZIP into `download/` and the destinations are
unused, restore execute permission and install the verified files:

```sh
install -Dm755 download/smithplates-x86_64-unknown-linux-gnu tools/smithplates
mkdir traits
cp download/smithplates.codegen.http.client-bindings.smithy \
   download/smithplates.codegen.http.model-policies.smithy \
   download/smithplates.codegen.http.smithy \
   download/smithplates.codegen.sql.service.smithy \
   download/smithplates.codegen.sql.smithy traits/
./tools/smithplates --version
```

Expect `smithplates 0.1.0`. For redistribution, use the notices from the
matching binary archive.

### Inspect the dry-run manifest

Compare `sha256sum rusty-smithy.json` with **Verify the executable manifest
and record its digest**, then [verify the manifest](../contributing/rust-distribution.md#executable-manifest).
Each `asset` has a `sha256`; byte sizes are in `smithplates-assets.json`.
The manifest describes a command, not permission to execute it.

`languages` lists `java`, `python`, `rust` and `typescript`; `keywords`
lists `http`, `jpa` and `sql`. `documentation` points to the [usage guides](README.md).
Require an exact OS, CPU and ABI match in `plugins[0].targets`. Stop on
`unsupported manifest target: <target>` rather than substituting a binary.

The `smithplates` plugin uses `smithy-run-v1`. Import all five `models`
before projection. The following **argument array fragment** uses absolute
paths for the unwrapped settings file and output directory:

```json
["--settings", "{settings}", "--output", "{output}"]
```

Replace each placeholder with one argument. Run the verified executable
without a shell in an empty output directory. Set `SMITHY_ROOT_DIR` to
the project root, send projected JSON on stdin and check stderr and exit status.

## Embed the generator

Only Rust hosts need the `-src.tar.gz` workspace. See
[Embed the generator in Rust](rust-embedding.md) for verification and setup.

## Build and verify distributions

For packagers, not CLI users: use native x86-64 Linux GNU, the
[pinned Rust toolchain](../../rust/rust-toolchain.toml), Python 3.11.4+
and Bubblewrap (`bwrap` with user namespaces enabled). From a checkout's
root, run:

```sh
python3 scripts/rust-dist/package.py --verify
```

The first build can fetch dependencies. Verification compares two clean
builds, checks the archives and standalone bytes, and tests the CLI and
a separate Rust host offline, including template edits and failure recovery.
Find the packages and checksums in `rust/target/dist/`. See the
[distribution guide](../contributing/rust-distribution.md) for manifest
checks and reproducibility requirements.
