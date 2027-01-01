# Feature-core model packages

`smithplates-http-core` owns the three canonical HTTP trait models and stages
`smithplates-http-models`; `smithplates-sql-core` owns the two canonical SQL
trait models and stages `smithplates-sql-models`. Both packages contain flat
`.smithy` assets plus `smithplates-model-assets.json` and
`smithplates-model-manifest.json` (schemaVersion 1, feature, version, names,
sizes and SHA-256 digests). `smithplates-codegen-core` owns shared APIs only
and must remain free of HTTP and SQL `.smithy` files.

Dependency order is codegen core, feature core/trait crates, model-only
package, then standalone providers (#273) and aggregate mirrors (#272).
Keep HTTP and SQL package versions aligned; aggregate mirror and provider
prerequisite cutover remains #272/#273/#278, not part of this fixture change.

## Local package fixture

The fixture lives in:

- `scripts/distribution/model_packages.py`: verifies explicit HTTP and SQL
  package directories against the aggregate workspace version (or
  `--version`), rejects non-canonical JSON and version mismatches, loads all
  five `.smithy` models and projects `model-package-fixture.smithy` through the
  pinned Smithy CLI (`scripts/lib/smithy-version`, resolved like the existing
  Coursier/Java setup) with the staged package directories as imports.
- `scripts/distribution/model-package-fixture.smithy`: the fixture model using
  traits from all five package models: `httpService` (HTTP core), `modelPolicy`
  (HTTP model policies), `omitUnset` (HTTP client bindings), `sqlService` (SQL
  service) and `sqlTable`/`sqlPrimaryKey` (SQL core).
- `rust/generator/examples/model_package_provider.rs`: reads only the projected
  JSON via `--model PATH` and calls the five standalone provider crates
  directly (HTTP Python, TypeScript, Rust; SQL Python and JPA Java). It does
  not validate package manifests or project Smithy; `model_packages.py` owns
  those checks. It does not use or build the aggregate `smithplates` executable.
- `scripts/distribution/test_model_packages.py`: covers real Smithy
  projection, generation, valid and invalid package model definition changes,
  actual feature-core staging scripts when sibling checkouts exist, and
  missing, extra, renamed, tampered, duplicate-key, unsafe-name,
  schema-invalid, non-canonical-JSON and version-mismatched packages.

Stage packages from the feature repositories, then pass their directories
explicitly:

```sh
python3 /path/to/smithplates-http-core/scripts/model_package.py stage /tmp/http-models
python3 /path/to/smithplates-sql-core/scripts/model_package.py stage /tmp/sql-models
python3 scripts/distribution/model_packages.py \
  --http-package /tmp/http-models --sql-package /tmp/sql-models
python3 scripts/distribution/test_model_packages.py
```

`--verify-only` checks packages and models without projecting or generating.
`--output DIR` keeps generated files; `--projection PATH` saves the projected
JSON. The expected version defaults to the aggregate generator/traits version;
pass `--version` to require another version. The fixture compares package bytes
with this repository's `rust/traits/models` mirror by default; pass
`--canonical-dir DIR` for another canonical mirror. `--no-canonical-check`
explicitly opts out; a missing canonical directory otherwise fails. The Rust
example can be invoked directly with `--model PATH --output DIR` to generate
from any projected JSON without package checks or Smithy projection.

Package verification and Smithy projection finish before Cargo starts.
Missing, extra, renamed or tampered assets therefore fail before provider
execution. Default comparison rejects even a tampered package whose inventory
and manifest were rehashed. The feature-core structural validator is only a
best-effort precheck; canonical byte equality and Smithy projection are the
authoritative model checks. `scripts/distribution/verify-linux.sh` runs this
test in CI. Rollback restores matching feature core revisions and aggregate
mirrors/pins together; do not mix package versions.
