# Change and verify Smithplates traits

Edit IDLs and supplemental checks in the owning feature repository:

| Owner | Files in `smithplates_traits::MODELS` order |
| --- | --- |
| [HTTP traits](https://github.com/Smithplates/smithplates-http-core/tree/main/traits) | `smithplates.codegen.http.smithy`, `smithplates.codegen.http.model-policies.smithy`, `smithplates.codegen.http.client-bindings.smithy` |
| [SQL traits](https://github.com/Smithplates/smithplates-sql-core/tree/main/traits) | `smithplates.codegen.sql.smithy`, `smithplates.codegen.sql.service.smithy` |

The [aggregate adapter](../../rust/traits/src/lib.rs) combines those imports
and checks in the same order as the feature trait crate slices: the three
HTTP `MODELS` entries, then the two SQL `MODELS` entries. It preserves the
public `MODELS`, `VERSION` and combined `validate_trait` behavior and applies
HTTP checks before SQL checks. The [aggregate trait tests](../../rust/traits/tests/traits.rs)
assert the slice order, embedded bytes, version alignment and identical
HTTP/SQL validation results and diagnostics. Feature cores own the canonical
model bytes and model packages; the aggregate owns the adapter and the
[checked `rust/traits/models` mirrors](../../rust/traits/models/) used by Java
assembly, fixtures and packaging. The distribution inventory and manifest
list HTTP before SQL and sort filenames alphabetically within each package.
Import the five files **once** before assembling an application model so
supporting shapes such as `DerivedStruct` resolve. No Smithplates JAR or JVM
trait provider is needed.

## Choose the validation layer

| Rule | Where to change it | Smallest check |
| --- | --- | --- |
| Selector, required member, type, conflict or declared default | [HTTP IDL](https://github.com/Smithplates/smithplates-http-core/tree/main/traits/models) or [SQL IDL](https://github.com/Smithplates/smithplates-sql-core/tree/main/traits/models) | [Clean Java assembly](#reproduce-the-clean-builds) |
| Applied value that passes Smithy validation but is invalid for Smithplates | `validate_trait` in [HTTP](https://github.com/Smithplates/smithplates-http-core/blob/main/traits/src/lib.rs) or [SQL](https://github.com/Smithplates/smithplates-sql-core/blob/main/traits/src/lib.rs) | [SDK cases](../../rust/traits/tests/traits.rs) |
| Reference to another shape, operation binding or query semantics | [HTTP validation](http-architecture.md) or [SQL extraction](sql-architecture.md) | [Generator tests](testing.md#unit-tests) |

Update [pins and mirrors](rust-distribution.md#update-provider-pins) together.
If the import set changes, update the feature trait crate slices, the
aggregate mirrors, the package inventory and the manifest checks. From
`rust/`, run `cargo test --locked -p smithplates-traits`; the trait tests
compare every embedded filename and byte with the directory, check slice and
version alignment, and verify combined supplemental rules. Deterministic
mirror/package parity tests live in
[`test_model_packages.py`](../../scripts/distribution/test_model_packages.py)
and [`test_manifest.py`](../../scripts/distribution/test_manifest.py). They
build feature-core-style HTTP/SQL packages from the aggregate mirror or
accept staged package directories, compare names, order, sizes and SHA-256
digests with the mirror and generated distribution inventory/manifest entries,
and reject missing, duplicate, extra, renamed, altered or tampered copies and
mismatched package metadata. Standalone provider prerequisite and workflow
checks live in
[`test_provider_packages.py`](../../scripts/distribution/test_provider_packages.py).
`check_mirrors` in
[package.py](../../scripts/distribution/package.py) remains the provider-source
tree comparison. Rollback restores matching feature-core revisions, aggregate
manifests/lockfile, mirrors and distribution assets together; don't mix
package versions or move feature models into `smithplates-codegen-core`.
Trait sources also belong to the [compatibility audit](rust-parity.md);
account for intentional extensions separately from the original definitions.

## Build and inspect the distribution

From the repository root with Python 3.11+:

```bash
python3 rust/traits/package.py
python3 -m zipfile -l target/smithplates-traits-0.1.0.zip
```

The [packager](../../rust/traits/package.py) reads the [crate version](../../rust/traits/Cargo.toml),
prints the archive path and checks all names and bytes. Use the printed
version if it changes. Expect `LICENSE` and the regular `.smithy` files in
the versioned directory, not links back into the checkout.

## Java Smithy

Extract the archive beside `smithy-build.json` in a scratch project. With
your application IDL in `model/`, use this complete build file:

```json
{
  "version": "1.0",
  "imports": ["smithplates-traits-0.1.0/models"],
  "sources": ["model"],
  "plugins": {"model": {}}
}
```

Run `smithy build --plugin model -c smithy-build.json` with Java Smithy
1.71.0. Inspect `build/smithy/source/model/model.json`. Do not load the
legacy plugin alongside the imports: its providers can rewrite trait nodes.
This check stops at assembly. For generation, see [Java `run::`](rust-java.md).

## Rust hosts

Register each `(filename, idl)` pair in `smithplates_traits::MODELS` as an
import. The strings are static; `VERSION` identifies the distribution.
For assembly-only tools, call `validate_trait` after Smithy validation with
the absolute trait ID and borrowed `serde_json::Value` for each application,
including members. Attach the target ID to errors. It does not mutate nodes.
The [generator normalizer](../../rust/generator/src/model.rs) already runs
supplemental checks on shapes and their named members.

## Reproduce the clean builds

From `rust/`, with Python 3.11+ and Java Smithy 1.71.0, run:

```bash
cargo test --locked -p smithplates-traits --test hosts -- --ignored --exact clean_java
```

This test uses `SMITHY` (not `SMITHY_BIN`) or `smithy` on `PATH`. The
[host tests](../../rust/traits/tests/hosts.rs) launch each CLI with a fresh
home and only `HOME` and `PATH`. Use an absolute launcher path. A downloader
may need network access. Check that the test ran, loaded the ZIP and
rejected the [invalid model](../../rust/traits/tests/invalid.smithy).

For a second assembler, set `SMITHY_RUST_CLI` to the absolute path of a Rust
Smithy CLI with the same build command and model output path. This is **not**
the Smithplates executable. Run from `rust/`:

```bash
cargo test --locked -p smithplates-traits --test hosts -- --ignored --exact java_and_rust
```

The Rust host imports the SDK strings. The test compares every projected
shape, including member traits, with the Java result.

## Provider audit

Smithy can accept the [provider fixture](../../rust/traits/tests/provider.smithy)
even when individual applications fail supplemental checks. Keep these
distinctions when changing the IDL:

- Smithy checks `httpCookieAuth.name` with `@length` and `@pattern`. It
  requires a static header name and problem title; Rust also rejects empty
  strings there. An empty header **value** is valid.
- `sqlDeriveSelect.projections` is a `Document`. Rust accepts `"*"` or
  entries with string `alias` and `source` and an optional case-insensitive
  `sum`, `count`, `max`, `min` or `avg`.
- `sqlManualMigration` needs a version of at least 2, distinct absolute table
  IDs and at least one dialect. Each supplied dialect has exactly one nonblank
  `up` or `performed` string. [Forward migrations](../usage/sql-plugin.md#forward-migrations)
  check the revision against the schema.
- Imported definitions do not rebuild applied nodes. Bare `@httpService`
  can project as `{}`. Read defaults such as `json`, `about:blank`, `"*"`,
  `inner`, `=` and `asc` from the definitions. Use the declared lowercase
  join and sort values; do not depend on provider case conversion.
