# Load Smithplates traits without a JVM plugin

The `smithplates-traits` ZIP contains five Smithy 2.0 files and the license.
They define 35 traits plus their supporting shapes, including `DerivedStruct`.
Import the whole `models` directory before assembling HTTP or SQL sources.
No Smithplates JAR, `TraitService` implementation, Scala runtime or template
engine is required.

## Build and inspect the distribution

From the repository root, with Python 3.11+ and a checkout that preserves
symbolic links:

```sh
python3 rust/traits/package.py
python3 -m zipfile -l target/smithplates-traits-0.1.0.zip
python3 -m zipfile -e target/smithplates-traits-0.1.0.zip target
```

The [packager](../../rust/traits/package.py) reads the version from
`rust/traits/Cargo.toml`. It checks the archive's complete file list and
compares the contents byte for byte with the originals. The canonical IDL is
listed in the [HTTP, model policy and client binding](../../modules/smithplates-http-ir/src/main/resources/META-INF/smithy/manifest),
[SQL schema](../../modules/smithplates-sql-ir/src/main/resources/META-INF/smithy/manifest)
and [SQL service](../../modules/smithplates-sql-service-ir/src/main/resources/META-INF/smithy/manifest)
manifests. Edit those sources. For a new file, add its manifest entry, a
relative symlink in `rust/traits/models` and an entry in `MODELS`. Both the ZIP
and `cargo package` ship regular files, so consumers need no links or checkout.

## Java Smithy

Extract the ZIP beside `smithy-build.json` and put application IDL in `model/`.
Use explicit imports with Smithy CLI 1.71.0:

```json
{
  "version": "1.0",
  "imports": ["smithplates-traits-0.1.0/models"],
  "sources": ["model"],
  "plugins": {"model": {}}
}
```

Run `smithy build --plugin model -c smithy-build.json`. Inspect
`build/smithy/source/model/model.json`. Keep the Maven dependency list empty
for this check. Loading the old plugin alongside the imports can install Java
providers that change the resulting trait nodes.

## Rust hosts

The [crate](../../rust/traits/src/lib.rs) exposes `VERSION` and `MODELS`.
Register every `(filename, idl)` pair as an **import** in the host's assembler.
The strings have static lifetime; no filesystem lookup is needed. After Smithy
validation, call `smithplates_traits::validate_trait(id, value)` for each
applied trait, including member traits. Pass the full shape ID of the trait
and a borrowed `serde_json::Value`. Attach the target shape ID to errors.
The function leaves the node unchanged.

## Reproduce the clean builds

From `rust/`, run the SDK tests and the isolated Java build. Use `SMITHY` to
override the `smithy` executable on `PATH`. A launcher that downloads the CLI
may need network access from an empty home directory.

```sh
cargo test --locked -p smithplates-traits
cargo test --locked -p smithplates-traits --test hosts -- --ignored --exact clean_java
```

For the two-host comparison, set `SMITHY_RUST_CLI` to the absolute path of a
Rust Smithy implementation supporting the same `build --plugin model -c`
command and output path. Run:

```sh
cargo test --locked -p smithplates-traits --test hosts -- --ignored --exact java_and_rust
```

The [host tests](../../rust/traits/tests/hosts.rs) use separate temporary
projects and empty homes, passing only `HOME` and `PATH` to each CLI. Java
imports the unpacked ZIP. The Rust test writes the SDK strings to its import
directory. Both load the public Petstore API and database, check applied
values and defaults, and reject a misplaced `@httpService`, a string
`maxLength` and an invalid cookie name. The comparison checks every shape
and member, including the definitions and applied trait values.

## Provider audit

The legacy modules register 5 HTTP, 14 SQL schema and 7 SQL service
providers. The remaining nine traits already use Smithy's dynamic traits.

| Legacy behavior | Data-only assembly and Rust checks |
| --- | --- |
| Marker traits, selectors, required members, scalar types, lists, conflicts and references | Smithy validates the unchanged IDL. Java reports `TraitTarget` or `TraitValue` for the negative fixtures. SQL table references modeled as strings still require resolution during extraction. |
| `httpCookieAuth` checks the cookie token | The member's `@length` and `@pattern` enforce the same rule at assembly. |
| `httpStaticHeader` rejects an empty name; `httpProblem` rejects an empty title | Smithy requires both fields but accepts empty strings. `validate_trait` rejects them after assembly. A header value may be empty. |
| `sqlDeriveSelect.projections` accepts `"*"` or a list | The IDL uses `Document`. `validate_trait` checks the form, string `alias` and `source`, and optional case-insensitive aggregate. Unsupported functions previously failed during SQL extraction. |
| Providers supply defaults and rebuild nodes | Dynamic nodes retain supplied values. Read omitted values from the IDL: HTTP serialization `json`, problem type `about:blank`, projections `"*"`, empty query lists, join type `inner`, operator `=` and direction `asc`. For example, bare `@httpService` produces `{}`. |
| Numeric conversion and SQL case folding | Smithy validates `Integer` directly, avoiding Java `intValue()` narrowing. Use the declared lowercase join and sort enum values; data-only assembly has no provider to lowercase them. |

Loading IDL alone does not invoke the Rust checks. The [provider fixture](../../rust/traits/tests/provider.smithy)
demonstrates values that pass assembly and fail supplemental validation.
Operation bindings, query semantics and projection transforms still belong
to their respective extraction and transformation steps.
