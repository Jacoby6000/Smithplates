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
  package directories, loads all five `.smithy` models and runs provider
  generation.
- `rust/generator/examples/model_package_provider.rs`: calls the five
  standalone provider crates directly (HTTP Python, TypeScript, Rust; SQL
  Python and JPA Java). It does not use or build the aggregate `smithplates`
  executable.
- `scripts/distribution/test_model_packages.py`: covers generation and
  missing, extra, renamed, tampered, duplicate-key, unsafe-name,
  schema-invalid, version-mismatched and rehashed packages.

Stage packages from the feature repositories, then pass their directories
explicitly:

```sh
python3 /path/to/smithplates-http-core/scripts/model_package.py stage /tmp/http-models
python3 /path/to/smithplates-sql-core/scripts/model_package.py stage /tmp/sql-models
python3 scripts/distribution/model_packages.py \
  --http-package /tmp/http-models --sql-package /tmp/sql-models
python3 scripts/distribution/test_model_packages.py
```

`--verify-only` checks packages and models without generating provider output.
`--output DIR` keeps generated files for inspection. The fixture compares
package bytes with this repository's `rust/traits/models` mirror by default;
pass `--canonical-dir DIR` to compare another mirror.

The fixture verifies the schema, inventory/manifest agreement and hashes before
starting Cargo. Missing, extra, renamed or tampered assets therefore fail
before provider execution. Default comparison rejects even a tampered package
whose inventory and manifest were rehashed. Rollback restores matching feature
core revisions and aggregate mirrors/pins together; do not mix package
versions.
