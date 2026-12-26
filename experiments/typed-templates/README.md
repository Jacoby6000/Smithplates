# Type-checked templates for the Rust generator

**Decision for [#122](https://github.com/Jacoby6000/Smithplates/issues/122): use
Askama with a checked subset for bundled and external templates.** Compile
bundled templates into Rust. Compile a consumer's override into a separate
WebAssembly module so they can replace it without rebuilding the generator.

This experiment renders the service constants from [client.ssp](../../templates/rust/src/http/client/client.ssp)
and `GetItemInput` from [models.ssp](../../templates/rust/src/http/models/models.ssp).
The client can be overridden. The model stays bundled so a test can catch
an override affecting the wrong artifact. The host supplies typed views for
one fixture; it does not read Smithy models or `outputs.json`.

## Try your own Askama template

Use Bash on Linux with rustup. The [toolchain file](rust-toolchain.toml)
selects Rust 1.100.1 and `wasm32-unknown-unknown`. From the repository root,
build the host once and copy the standalone pack scaffolding into a new directory:

```bash
cd experiments/typed-templates
unset CARGO_TARGET_DIR
cargo build --locked --release --manifest-path host/Cargo.toml
author=$(mktemp -d)
cp -R pack/{src,build.rs,Cargo.toml,Cargo.lock} "$author"
mkdir "$author/templates"
```

Write two files. `client.txt` is the entry point. The include name is yours.

```bash
cat > "$author/templates/client.txt" <<'EOF'
{% include "header.txt" %}
pub const SERVICE_ID: &str = {{ crate::quote(&service.id) }};
EOF
echo '// Client for {{ service.id }}' > "$author/templates/header.txt"
./render.sh "$author"
```

The first line should read `// Client for example#Catalog`. Edit just the
include and change the input:

```bash
echo '// SDK for {{ service.id }}' > "$author/templates/header.txt"
SERVICE_ID='example#Orders' ./render.sh "$author"
```

You should see `// SDK for example#Orders`, a quoted `SERVICE_ID`, then the
unchanged model. `render.sh` builds only the pack. It stops on a compile
error instead of running the last successful build. To distribute a prebuilt
override, copy `template_pack.wasm`; the host needs neither Cargo nor a
separate Wasm runtime to load it:

```bash
host/target/release/template-probe \
  "$author/target/wasm32-unknown-unknown/release/template_pack.wasm"
```

### Catch an error before rendering

The fixture always has a version. Put a bad helper call inside the branch
for missing versions:

```bash
echo '{% if service.version.is_none() %}{{ crate::quote(42) }}{% endif %}' \
  >> "$author/templates/header.txt"
./render.sh "$author"
```

Expect `E0308`: `quote` takes `&str`, not an integer. Compilation fails
without writing either fragment. Stable Rust reports the derive site for
this type error. For the template filename, line and offending argument,
use Askama's optional `nightly-spans` diagnostics:

```bash
rustup toolchain install nightly-2026-12-22 --profile minimal --target wasm32-unknown-unknown
cargo +nightly-2026-12-22 check --locked --manifest-path "$author/Cargo.toml" \
  --target wasm32-unknown-unknown --features askama/nightly-spans
```

This points to `templates/header.txt:2:51`. Replace `42` with `"unknown"`
and rerun `./render.sh "$author"`.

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
  instance with a memory limit and fuel budget. Building a pack runs Cargo
  on the author's machine; only build source you trust.

## Why Askama

[Sailfish](pack/templates/client.stpl) also passed the type checks and
lets SSP authors write familiar Rust statements. [Askama](pack/templates/client.txt)
keeps loops, conditional output and includes in the template while moving
helper implementations into ordinary Rust. Its optional source diagnostics
identified the exact expression in an included file. That matters when an
author has only the pack and a compiler error. Keep the pruning check;
unrestricted Askama alone did not meet the requirement.

Before shipping, [#123](https://github.com/Jacoby6000/Smithplates/issues/123)
needs full binding types, source diagnostics and checks for any additional
syntax. [#124](https://github.com/Jacoby6000/Smithplates/issues/124) needs
deck selection, a contract fingerprint for stale packs (an export name alone
cannot detect all schema changes), and all-or-nothing artifact writes.

## Reproduce

Run `./lint.sh` and `./verify.sh` here. The latter compares both engines
against the [Rust golden](../../templates/rust/tests/http-json-client-api/expected/src/generated/example),
then builds an independent client pack, edits its include and checks the
host hash. It exercises a new Askama entry point and include, invalid fields,
wrong bindings, invalid optional access, helper errors in a skipped branch,
renamed view fields and a stale module export. Only trailing whitespace at
the end of each fragment is normalized.

### Measurements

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
