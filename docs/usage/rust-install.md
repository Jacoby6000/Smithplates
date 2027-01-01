# Install the Smithplates CLI

Install one executable and five Smithy trait definitions. This is an
**unreleased preview**: different builds can report `0.1.0`. Use the
same commit for the executable and traits.

The prebuilt CLI reads projected Smithy JSON and runs offline without
Rust or a JVM. For a first project from `.smithy` files, [set up Java
Smithy](getting-started.md) first. The tutorials use the bundled generators,
not [standalone providers](#standalone-provider-packages).

## Platform support

This binary is for **x86-64 Linux with glibc 2.34+** only. Check the host:

```sh
uname -sm
getconf GNU_LIBC_VERSION
```

Expect `Linux x86_64` and `glibc 2.34` or newer. The binary also needs
`libgcc_s` and `/proc/self/fd`. It won't run on musl, including standard
Alpine Linux. [Tests on other platforms](../contributing/rust-distribution.md#native-package-dry-runs)
don't provide downloads.

## Verify and unpack

Run from your **project root** (`widget-demo/` in the tutorials). Start
without `download/`, `tools/smithplates` or `traits/`.

Sign in to GitHub. Use the [successful Rust generator run](https://github.com/Smithplates/Smithplates/actions/runs/53084269388)
on `Smithplates/Smithplates` → `main`, commit
`9747b957d19707b454984347436f0dc3035db720`.

[Download the build ZIP](https://github.com/Smithplates/Smithplates/actions/runs/53084269388/artifacts/18379109595)
and extract its contents directly into `download/`. **Or**, with a signed-in
[GitHub CLI](https://cli.github.com/), run:

```sh
gh run download 53084269388 --repo Smithplates/Smithplates \
  --name smithplates-linux-x86_64-9747b957d19707b454984347436f0dc3035db720 \
  --dir download
```

**Missing or expired artifact?** [Build the same commit from source](#build-from-source).
Don't substitute another `0.1.0` build.

Verify the **binary tarball**, not the ZIP or `-src.tar.gz`. The digest
below is from **verify → Run cargo xtask ci** in that run.

```sh
dist=smithplates-0.1.0-x86_64-unknown-linux-gnu
digest=1cbbe082095e21e884526db07d5a0994067d9734a8b83e571e7af51109f44160
printf '%s  %s\n' "$digest" "download/$dist.tar.gz" | sha256sum -c -
(cd download && sha256sum -c "$dist.tar.gz.sha256")
```

**Stop unless both checks print `OK`.** For `No such file or directory`,
check that the `-gnu.tar.gz` archive and its `.sha256` file are directly
under `download/`. A bundled checksum alone can't verify the archive's
origin. In the same shell, install the verified files:

```sh
tar -xzf "download/$dist.tar.gz" -C download
install -Dm755 "download/$dist/bin/smithplates" tools/smithplates
mkdir traits && cp "download/$dist/models/"*.smithy traits/
```

## Check the installation

```sh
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

**Tutorial:** stay in `widget-demo/` with `.venv` active. Continue to
[call a FastAPI route](../tutorials/http.md) or
[use a SQLite repository](../tutorials/sqlite.md).

**Existing project:** [configure Java Smithy](rust-run.md#run-with-java-smithy)
or [pass projected JSON directly](rust-run.md#run-directly). If a command
uses `smithplates` without `./tools/`, run `export PATH="$PWD/tools:$PATH"`.

## Build from source

If the download is unavailable, build the pinned commit instead. You need
Git, [rustup](https://rustup.rs/), a C linker and access to GitHub and
crates.io. The checkout selects [Rust 1.101.0](../../rust/rust-toolchain.toml).
You don't need a GitHub account for this path.

Start in the same project root without `smithplates-src/`, `tools/smithplates`
or `traits/`. This block returns to the project root:

```sh
(
  set -e
  rev=9747b957d19707b454984347436f0dc3035db720
  git init -q smithplates-src
  cd smithplates-src
  git fetch --depth 1 https://github.com/Smithplates/Smithplates.git "$rev"
  git checkout --detach "$rev"
  cd rust
  cargo build --locked --release --bin smithplates --target-dir target
)
```

After a successful build, copy both the CLI and its traits:

```sh
install -Dm755 smithplates-src/rust/target/release/smithplates tools/smithplates
mkdir traits && cp smithplates-src/rust/traits/models/*.smithy traits/
```

[Check the installation](#check-the-installation) and continue with your project.

## Standalone provider packages

**Skip this section for the bundled CLI.** It already includes all five
generators and ships all five trait definitions.

Each [standalone provider](rust-run.md#run-one-generator) supplies one
executable. It needs one model package, **not** the `Smithplates/Smithplates`
package or executable. These are the preview prerequisites, not published
releases:

- **HTTP:** [smithplates-http-python](https://github.com/Smithplates/smithplates-http-python),
  [smithplates-http-typescript](https://github.com/Smithplates/smithplates-http-typescript)
  and [smithplates-http-rust](https://github.com/Smithplates/smithplates-http-rust) use
  `Smithplates/smithplates-http-core:v0.1.0` (`smithplates-http-models`
  0.1.0, three trait files).
- **SQL:** [smithplates-sql-python](https://github.com/Smithplates/smithplates-sql-python)
  and [smithplates-jpa-java](https://github.com/Smithplates/smithplates-jpa-java) use
  `Smithplates/smithplates-sql-core:v0.1.0` (`smithplates-sql-models`
  0.1.0, two trait files).

Import that package's traits into Java Smithy before projection. Send
projected Smithy 2.0 JSON to the executable on stdin. Install the
[runtime libraries](support.md) separately in your application.

## Change builds

Replace the executable and matching traits together. Keep the settings,
runtime versions and any [edited renderer sources](rust-custom-templates.md#edit-renderer-sources)
with that build. [Rust hosts](rust-embedding.md) and renderer edits need the
matching source workspace. Generate into a fresh directory and compare
before switching. To roll back, restore the whole set and regenerate.
Keep `LICENSE` and `licenses/` when redistributing the binary archive.
