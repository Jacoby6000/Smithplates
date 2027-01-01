# Feature-core model packages

`smithplates-http-core` owns the three canonical HTTP trait models and stages
`smithplates-http-models`; `smithplates-sql-core` owns the two canonical SQL
trait models and stages `smithplates-sql-models`. Both packages contain flat
`.smithy` assets plus `smithplates-model-assets.json` and
`smithplates-model-manifest.json` (schemaVersion 1, feature, version, names,
sizes and SHA-256 digests). `smithplates-codegen-core` owns shared APIs only
and must remain free of HTTP and SQL `.smithy` files.

Dependency order is codegen core, feature core/trait crates, model-only
package, then standalone providers and aggregate mirrors. Standalone provider
release prerequisites, aggregate bundled pins and mirrors all follow that
feature-core order. Keep HTTP and SQL package versions, provider release
prerequisites and aggregate pins aligned.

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
  schema-invalid, non-canonical-JSON and version-mismatched packages. It also
  builds deterministic feature-core-style packages from the aggregate mirror
  and checks mirror/package names, order, sizes and SHA-256 digests, rejecting
  missing, duplicate, extra, renamed, altered, symlinked and rehashed copies
  and mismatched package metadata.
- `scripts/distribution/test_manifest.py`: stages a distribution and checks
  that manifest and inventory model entries match feature-core-style packages
  and the mirror, including order, sizes and digests; it rejects missing,
  duplicate, extra, renamed, altered or tampered distribution copies and
  mismatched package/manifest/inventory metadata.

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
test in CI.

## Standalone provider packages

The five standalone provider repositories declare only their feature-core
model package in release metadata and release workflows:

- `smithplates-http-rust`, `smithplates-http-python` and
  `smithplates-http-typescript` depend on
  `Smithplates/smithplates-http-core:v0.1.0` (`smithplates-http-models` 0.1.0,
  three HTTP trait models).
- `smithplates-sql-python` and `smithplates-jpa-java` depend on
  `Smithplates/smithplates-sql-core:v0.1.0` (`smithplates-sql-models` 0.1.0,
  two SQL trait models).

No provider dependency graph includes `Smithplates/Smithplates`. The model
package supplies only trait IDLs for Smithy projection; each provider release
ships only its standalone executable and reads projected JSON on stdin.
Runtime libraries remain separate application prerequisites documented in each
provider README.

In either feature-core checkout, run `python3 scripts/model_package.py release DIR`
to stage the registry v1 upload locally. Use a fresh directory. It contains
`rusty-smithy.json` and the ordered model assets listed in that manifest.
The `stage` and `verify` commands use a separate internal format with sizes,
an inventory and `smithplates-model-manifest.json`. Use the internal format
for the projection and mirror checks below. All three commands run locally.

Each provider adds `.github/workflows/release.yml` following the guarded plugin
release pattern: `pull_request`, `workflow_dispatch` and protected exact
`vX.Y.Z` tags build the release binary, stage it with the pinned
`rusty-smithy-registry-impl` actions and its exact model package dependency,
validate the manifest version, dependencies, asset SHA-256, protocol and
arguments with `jq`, run the staged binary offline against an existing small
fixture with an expected output grep, and upload `dist/`. Publication and
registry request stay gated by `vars.SMITHPLATES_RELEASES_ENABLED == 'true'`,
protected created tag and repository identity checks, `plugin-release` and
`registry-request` environments and the pinned repository IDs. This change does
not create tags, publish releases, submit registry packages or enable
variables.

The standalone provider fixture lives in:

- `scripts/distribution/provider_packages.py`: validates provider staged
  manifests, binary SHA-256 and assets, release workflow dependency
  declarations and the dependency graph, stages feature-core model packages
  with explicit feature-core checkout scripts or `model_packages.stage_package`,
  rejects missing, tampered, rehashed or version-mismatched model packages
  before any provider runs, projects feature-specific fixture models through
  the pinned Smithy CLI using only the feature model package, and executes
  standalone provider binaries offline with no aggregate executable invocation.
- `scripts/distribution/provider-http-fixture.smithy` and
  `scripts/distribution/provider-sql-fixture.smithy`: feature-isolated fixture
  models using only the HTTP or SQL trait models.
- `scripts/distribution/test_provider_packages.py`: deterministic tests for
  workflows, manifests, dependency closure, rejections before execution and
  offline fixture runs without sibling checkouts; when sibling provider
  checkouts and release binaries exist locally, it also validates the real
  workflows and binaries.

Pass explicit staged model packages and provider checkouts, or let the fixture
stage feature-core packages with the feature-core scripts:

```sh
python3 scripts/distribution/provider_packages.py \
  --http-core-checkout /path/to/smithplates-http-core \
  --sql-core-checkout /path/to/smithplates-sql-core \
  --provider-checkout smithplates-http-rust=/path/to/smithplates-http-rust \
  --provider-checkout smithplates-http-python=/path/to/smithplates-http-python \
  --provider-checkout smithplates-http-typescript=/path/to/smithplates-http-typescript \
  --provider-checkout smithplates-sql-python=/path/to/smithplates-sql-python \
  --provider-checkout smithplates-jpa-java=/path/to/smithplates-jpa-java \
  --stage-script /path/to/rusty-smithy-registry-impl/scripts/stage.py
python3 scripts/distribution/test_provider_packages.py
```

Use `--http-package` and `--sql-package` for already staged model package
directories, `--provider-package NAME=DIR` for staged release `dist/`
directories, `--provider-binary NAME=PATH` for explicit binaries,
`--verify-only` to validate packages, workflows and manifests without
projection or execution, and `--projection-dir` to keep projected fixture JSON.
Without core checkouts the fixture stages deterministic feature-core-style
packages from the aggregate mirror through `model_packages` helpers; the
canonical byte comparison still rejects rehashed packages. `verify-linux.sh`
runs the tests in CI without sibling checkouts.

Keep provider release version/tag, the `v0.1.0` feature-core model package and
runtime pins aligned. Rollback restores the previous provider executable and
the matching feature-core model package together, then regenerates into a fresh
output directory and compares it before switching. Never mix model package
versions or restore `Smithplates/Smithplates` as a provider dependency.

## Aggregate mirror and distribution parity

`smithplates-http-core` and `smithplates-sql-core` own the canonical model
bytes and model-only packages. The aggregate `smithplates-traits` crate owns
only the adapter exports (`MODELS`, `VERSION` and combined `validate_trait`)
and the checked `rust/traits/models/` mirrors; its `MODELS` keeps the existing
five-import order from the feature trait crate slices. Distribution
`assets.MODELS` and manifest model lists use the feature-core package order:
the three HTTP models followed by the two SQL models.

`model_packages.py` exposes `stage_package()` to build a deterministic
feature-core-style HTTP or SQL package from the canonical local mirror (or a
supplied `canonical_dir`), and `verify_packages_against_mirror()` and
`verify_distribution_models()` to compare names, order, sizes and SHA-256
digests across mirror, package metadata, package asset bytes, distribution
inventory and distribution manifest entries. Staged directories from the
feature repositories remain accepted. The deterministic tests in
`test_model_packages.py` and `test_manifest.py` need no sibling checkout;
when the sibling feature-core staging scripts are present, the fixture test
also verifies packages staged by those scripts. Missing, duplicate, extra,
renamed, symlinked, altered or rehashed model copies, tampered inventory or
manifest hashes/sizes/versions/order, and mismatched package metadata all
fail. `check_mirrors` in
[package.py](../../scripts/distribution/package.py) continues
to compare the provider source trees, including the feature trait crate
`models/` directories; the package parity tests cover package format and
distribution model entries. `smithplates-codegen-core` must stay free of
feature model files.

For rollback, [revert the full integration](rust-distribution.md#update-provider-pins)
and restore the matching staged packages, distribution assets and provider
prerequisites. The aggregate embeds the models from the Git-pinned trait
crates. Standalone installations resolve the feature-core model packages
before projection. Change canonical models in the HTTP or SQL core and
refresh the aggregate mirrors from those sources.
