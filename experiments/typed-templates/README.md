# Type-checked templates for the Rust generator

**Decision for [#122](https://github.com/Jacoby6000/Smithplates/issues/122): use
Askama with a checked subset for bundled and external templates.** Give
the generator a directory of template sources. It validates, compiles and
loads them automatically. Edit a file and run the same command again.

This experiment renders the service constants from [client.ssp](../../templates/rust/src/http/client/client.ssp)
and `GetItemInput` from [models.ssp](../../templates/rust/src/http/models/models.ssp).
The client can be overridden. The model stays bundled so a test can catch
an override affecting the wrong artifact. The host supplies typed views for
one fixture; it does not read Smithy models or `outputs.json`.

## Try your own Askama template

Use `template-probe --templates DIRECTORY`. The only required file in that
directory is `client.txt`. You can include other `.txt` files alongside it.

Use the complete Askama distribution on x86-64 Linux with glibc, zlib and
the system GCC linker toolchain (`/usr/bin/cc`, including development
libraries). Keep `template-probe` and its `compiler/` directory together.
From the unpacked directory, add it to your search path:

```bash
export PATH="$PWD:$PATH"
```

The first run works offline with an empty cache. No Rust installation or
source checkout is required. To build a distribution, see [Reproduce](#reproduce).

Create a client template and an include in a new directory:

```bash
author=$(mktemp -d)
cat > "$author/client.txt" <<'EOF'
{% include "header.txt" %}
pub const SERVICE_ID: &str = {{ crate::quote(&service.id) }};
EOF
echo '// Client for {{ service.id }}' > "$author/header.txt"
template-probe --templates "$author"
```

The first line should read `// Client for example#Catalog`. Edit just the
include and change the input:

```bash
echo '// SDK for {{ service.id }}' > "$author/header.txt"
SERVICE_ID='example#Orders' template-probe --templates "$author"
```

You should see `// SDK for example#Orders`, a quoted `SERVICE_ID`, then the
unchanged model. Omitting `--templates` uses the built-in templates.

### Catch an error before rendering

The fixture always has a version. Put a bad helper call inside the branch
for missing versions:

```bash
echo '{% if service.version.is_none() %}{{ crate::quote(42) }}{% endif %}' \
  >> "$author/header.txt"
template-probe --templates "$author"
```

Expect `E0308`: `quote` takes `&str`, not an integer. Compilation fails
without writing either fragment or falling back to the last successful build.
The diagnostic points to `header.txt:2:51`. Replace `42` with `"unknown"`
and rerun `template-probe --templates "$author"`.

## Automatic compilation

The [host compiler](host/src/compiler.rs) snapshots the template files and
uses embedded Rust sources, manifest and lockfile. On a cache miss it finds
the private compiler beside the executable, clears the build environment and
runs `cargo build --frozen` against the bundled sources in a temporary
project. The system linker handles native build scripts and procedural
macros. The bundled linker produces the override module. Askama's
`nightly-spans` maps type errors back to the original template.

The cache lives under `$XDG_CACHE_HOME/smithplates/template-probe` (default
`~/.cache/smithplates/template-probe`). Its key includes template names and
contents, the embedded sources, dependencies, engine, target, toolchain
and probe version. Unchanged templates reuse the compiled module without
starting a compiler. Each invocation still renders the current input.
The cache must allow executing build scripts. It has no eviction policy;
remove the directory between runs to reclaim space.

## What gets checked

- Both engines compile field accesses, loops, optional values and helper
  calls against the [same Rust types](pack/src/lib.rs). The external module
  decodes a `Service`, not a map. A model's `fields` cannot be read from it.
- Askama can discard a literal `if false` branch or an `is defined` test
  before rustc sees it. The [build check](pack/build.rs) uses Askama's parser
  to reject conditions flagged for this optimization, including in nested
  branches and includes. Use a typed predicate such as `service.version.is_none()`.
  The experiment accepts text, comments, expressions, `if`, `for` and
  same-directory `.txt` includes. Other tags, including unused macro
  definitions, fail closed. Only referenced fragments are compiled.
- The [host](host/src/main.rs) uses Wasmi 2.0.6 in process with no imports.
  It requires a `render_service_v1` export, sends a Postcard 1.2.0 service
  value and reads a bounds-checked UTF-8 result. Each render uses a fresh
  instance with a memory limit and fuel budget. Use trusted template sources:
  isolation during rendering does not sandbox the build.

## Why Askama

[Sailfish](pack/templates/client.stpl) also passed the type checks and
lets SSP authors write familiar Rust statements. [Askama](pack/templates/client.txt)
keeps loops, conditional output and includes in the template while moving
helper implementations into ordinary Rust. Its source diagnostics
identified the exact expression in an included file. That matters when an
author sees only a template and a compiler error. Keep the pruning check;
unrestricted Askama alone did not meet the requirement.

Before shipping, [#123](https://github.com/Jacoby6000/Smithplates/issues/123)
needs full binding types, source diagnostics and checks for any additional
syntax. [#124](https://github.com/Jacoby6000/Smithplates/issues/124) needs
deck selection, cache invalidation across deck changes and all-or-nothing
artifact writes.

## Reproduce

From `experiments/typed-templates` on an x86-64 Linux build machine with
rustup, run `./bundle.sh`. This builds the host with [the stable
pin](rust-toolchain.toml), installs [the dated nightly](compiler-channel)
and `wasm32-unknown-unknown` at packaging time, and copies the compiler,
host and target libraries, linkers and notices from the actual sysroot.
`cargo vendor --locked` supplies dependencies from `pack/Cargo.lock` and
the relative source configuration. Packaging may download missing inputs.
Distribute the entire `target/askama/` directory. `./bundle.sh sailfish`
builds the comparison distribution in `target/sailfish/`.

Run `./lint.sh` and `./verify.sh` here. Verification requires Bubblewrap
(`bwrap`) with unprivileged user namespaces. It builds both distributions
and compares their output with the [Rust golden](../../templates/rust/tests/http-json-client-api/expected/src/generated/example).
Only trailing whitespace at the end of each fragment is normalized.

The [test harness](run-isolated.sh) mounts each bundle read-only at a new
path, exposes the system libraries and `/usr/bin/cc`, and starts with a
clean home, empty cache, unusable search path, isolated network and no
checkout or host Rust tools. It tests source-only edits, missing includes,
wrong bindings, invalid optional access, and recovery after a fix. A second
fresh home exercises the exact Askama include diagnostic. Hiding `compiler/`
checks that cache hits work and edits fail without stale output.

### Measurements

On x86-64 Linux, `du -sh` reported **690 MiB** per uncompressed
distribution, including 602 MiB of compiler libraries and targets, 37 MiB
of compiler executables, 32 MiB of vendored sources and 18 MiB of notices.
The first override used **56 MiB** of cache for Askama or **39 MiB** for
Sailfish. These figures exclude the packaging machine's downloads and build
directories. The prototype has no cross-platform packaging, binary signing
or update mechanism.

Initial engine comparison at `0ebe5ed4`, before adding automatic compilation:
Linux x86-64, Core Ultra 9 285H, Rust 1.100.1, locked dependencies, cached
crate downloads and fresh target directories for each clean build:

| Measurement | Askama 0.16.1 | Sailfish 0.11.12 |
| --- | ---: | ---: |
| Clean host build, release | 30.49 s | 23.32 s |
| Clean external pack build, release | 10.23 s | 12.47 s |
| Incremental pack check after include edit | 269 ms | 320 ms |
| Incremental pack build, release | 436 ms | 657 ms |
| Native client + model render, median | 601 ns | 536 ns |
| Host including Wasmi | 2,785,864 B | 2,787,080 B |
| Client override module | 42,689 B | 42,794 B |

Time `cargo build --release` separately for the host and the standalone
pack using `--locked --no-default-features --features askama` or
`--features sailfish` in place of Askama. For the pack add
`--target wasm32-unknown-unknown`; use `client.stpl` and `version.stpl` for
Sailfish. Warm `cargo check` once with the same target and features, rename
`SERVICE_VERSION` in the include and time `check` and the release build again.
Build times are single wall-clock samples. `template-probe --bench` times
100,000 native pairs; the table uses five runs per engine. These figures
exclude model extraction, Wasm loading and file I/O from the render time.
