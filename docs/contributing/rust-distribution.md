# Build and verify the Rust distribution

Use a branch build to rehearse packaging. For publication, use only the
[release candidate](release.md) and its protected tag. Three workflows
produce different evidence:

| Workflow | What to use |
| --- | --- |
| [Native package dry run](../../.github/workflows/rust-native.yml) | Linux ARM64, both macOS architectures and Windows x64 smoke tests. No downloads. |
| [Rust generator](../../.github/workflows/rust-generator.yml) | Linux x86-64 smoke test, fixture and example checks; preview archives and checksums in `smithplates-linux-x86_64-<commit SHA>`. |
| [Rust distribution](../../.github/workflows/rust-distribution.yml) | Archives, checksums, standalone executable, five IDLs, inventory and manifest in `smithplates-X.Y.Z-linux-x86_64-<commit SHA>`. |

The generator and distribution jobs run the native smoke test during `--verify`
on the bytes they package. Only `x86_64-unknown-linux-gnu` gets the full offline and
reproducibility checks. Publication and catalog review require a
[protected tag and separate approvals](#approve-publication-and-registration).
No workflow publishes crates.

## Update provider pins

Treat the aggregate manifests, lockfile and resource mirrors as one change.
Use [the ownership map](architecture.md#provider-boundaries) to find the
source, not a sibling checkout or the latest branch head.

1. Pin reviewed **full Git revisions** in each dependent manifest. Start
   with codegen core, then the feature cores and their trait crates, then
   the language libraries. Update their lockfiles. In this workspace check
   [generator dependencies](../../rust/generator/Cargo.toml) and
   [trait dependencies](../../rust/traits/Cargo.toml) together with
   [Cargo.lock](../../rust/Cargo.lock). A trait crate and its feature
   core must come from the same revision. Pin SQL Python before JPA: the
   `smithplates-sql-python-settings` dependency in JPA must resolve to the
   aggregate's SQL Python revision.
2. From `rust/`, inspect `cargo metadata --locked --format-version 1` and
   `cargo tree --locked --duplicates`. Require one Cargo identity for each
   shared crate. Check the resolved Git commits, not just package versions.
   Reject path dependencies outside the packaged workspace. Check the
   binary archive for each dependency's license and notices, including
   nested source notices such as the Unicode license in `regex-syntax`.
3. Refresh [all five IDLs](rust-traits.md) and the [resource and page mirrors](template-authoring.md#layout).
   Include both Rust client decks (`outputs.json` and `get.json`) and the files
   they reference. From `rust/`, run `cargo test --workspace --locked`. The [trait tests](../../rust/traits/tests/traits.rs)
   compare the imports with `MODELS`. The [planner test](../../rust/generator/src/planner.rs)
   compares the local copies with bytes from the linked crates. It can't
   detect a new provider file that nobody copied. Provider-owned telemetry
   helpers mirror under `templates/python/src/http/telemetry/` and
   `templates/python/src/db/telemetry/`. The aggregate resolves the legacy
   `classpath:python/src/telemetry` from those two providers. Keep only the
   two provider directories in the source archive.
4. Check [raw output and diagnostics](rust-generator.md#host-checks), then
   run `./validate` and [verify the distribution](#check-the-build) from
   the repository root. Before building the packaged CLI, `check_mirrors`
   in [package.py](../../scripts/distribution/package.py) uses `cargo metadata`
   to locate the pinned provider trees. It checks the full inventory of
   `traits/models/`, `generator/resources/` and `generator/templates/` in
   both directions. Missing, extra or changed files fail the build.
   Aggregate-only `generator/templates/external/` fixtures are excluded.
   The deterministic parity tests in
   [`test_model_packages.py`](../../scripts/distribution/test_model_packages.py)
   and [`test_manifest.py`](../../scripts/distribution/test_manifest.py) also
   build feature-core-style HTTP/SQL packages from the mirror or staged
   directories and compare mirror, package and distribution inventory/manifest
   model names, order, sizes and SHA-256 digests. The standalone provider
   fixture in
   [`test_provider_packages.py`](../../scripts/distribution/test_provider_packages.py)
   runs in the same Linux verification and validates guarded provider release
   workflows, feature-core-only dependency graphs and offline provider binaries
   without requiring sibling checkouts in CI.
5. Verify the extracted source builds without adjacent checkouts. The
   archive doesn't vendor dependencies. The first locked build can fetch
   Git and registry sources; the frozen rebuild must use cached sources.
   Run the packaged CLI offline and compare edited Python HTTP and SQL,
   TypeScript and Rust pages as well as bundled output.

If any check fails, stop. Revert the complete integration change, including
the Rust adapters, manifests, lockfile, mirrors, packaging checks and test
harnesses. Rebuild from clean sources and repeat the
comparisons and offline checks. Don't move a tag or mix old pages with a
new executable. For a published package, follow [release recovery](#recover-from-a-failure).

Feature-core model packages are owned by `smithplates-http-core` and
`smithplates-sql-core`; see the [model package fixture](model-packages.md).
The aggregate owns only the `smithplates-traits` adapter exports and the
checked `rust/traits/models` mirrors. Standalone provider release packages and
their guarded `Release` workflows declare only the matching feature-core model
package (`Smithplates/smithplates-http-core:v0.1.0` for the HTTP providers,
`Smithplates/smithplates-sql-core:v0.1.0` for SQL Python and JPA Java), never
`Smithplates/Smithplates`. The provider fixture validates those workflows,
staged manifests, dependency graphs and offline feature-isolated generation,
and rejects missing, tampered, rehashed or version-mismatched model packages
before execution. Provider releases stay unapproved until maintainers enable
the existing release guards and environments; no local fixture creates tags,
publishes releases or registers packages. Model package parity tests compare
mirror and distribution model copies, inventory and manifest entries against
the canonical feature-core format and reject missing, duplicate, extra,
renamed, altered or tampered copies and mismatched package metadata.
`check_mirrors` above remains the provider-source comparison and is kept
separate from package parity. Keep aggregate provider/trait pins, provider
release versions and package versions aligned. Roll back the whole aggregate
integration together with matching feature-core revisions, distribution
assets and standalone provider prerequisites; never mix package
versions or move feature models or telemetry resources into
`smithplates-codegen-core`.

## Native package dry runs

For a local check, use Python 3.11.4+ (`python` on Windows) and rustup.
From the root, check the host, then substitute that exact tuple for the
Apple silicon example:

```sh
(cd rust && rustc --print host-tuple)
python3 scripts/distribution/package.py --smoke aarch64-apple-darwin
```

The generator job verifies Linux x86-64 on every PR. PRs from the same
repository also run smoke tests on the other four
[native runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
if they change any of these paths:

- `.github/workflows/rust-native.yml` or `.github/workflows/rust-distribution.yml`
- `.gitattributes` or `LICENSE`
- `scripts/distribution/**` except the Linux-only checks listed below
- `rust/**` except `rust/xtask/**`, `rust/generator/tests/**` and `rust/traits/tests/**`
- `templates/*/base_config.json` or `templates/*/src/**`

Changes confined to `check-fixtures.sh`, `verify-linux.sh`, `test-offline.sh`,
`consumer.rs`, `manifest.py`, `test_manifest.py`, `schemas/v1/common.schema.json`
or `schemas/v1/release.schema.json` under `scripts/distribution/` run only the
generator job. New files there trigger all five targets by default.

The host tuple and runner architecture must agree.

| Runner | Required native host | Standalone file |
| --- | --- | --- |
| `ubuntu-24.04` | `x86_64-unknown-linux-gnu` | `smithplates-x86_64-unknown-linux-gnu` |
| `ubuntu-24.04-arm` | `aarch64-unknown-linux-gnu` | `smithplates-aarch64-unknown-linux-gnu` |
| `macos-15-intel` | `x86_64-apple-darwin` | `smithplates-x86_64-apple-darwin` |
| `macos-15` | `aarch64-apple-darwin` | `smithplates-aarch64-apple-darwin` |
| `windows-2025` | `x86_64-pc-windows-msvc` | `smithplates-x86_64-pc-windows-msvc.exe` |

`--smoke` builds once from the unpacked source archive with the pinned
toolchain and locked dependencies. It compares the six files to the archive
and inventory (version, target, names, sizes and SHA-256), then discards the
package. For execution failures, check [smoke.py](../../scripts/distribution/smoke.py):
both the standalone file and `bin/smithplates` (`.exe` on Windows) must
report the version, read stdin, generate a TypeScript client and pick up an
include edit from `API` to `SDK`. Paths contain spaces. The test uses
absolute executable paths and no toolchain on `PATH`.

Do not promote a target on a smoke result, skipped job or missing run.
Require full native checks on the actual upload before changing the
[supported platforms](../usage/rust-install.md#platform-support). Linux ARM64
still needs the full job. macOS and Windows need replacements for Bubblewrap
and ELF library discovery. Defer other targets until native runners and
tests exist.

## Check the build

Use a clean checkout on x86-64 Linux with glibc, the
[pinned Rust toolchain](../../rust/rust-toolchain.toml), Python 3.11.4+
and Bubblewrap (`bwrap` with user namespaces enabled). Run from the root.
The packager replaces matching files in `rust/target/dist/`; keep downloads
elsewhere.

For archives and standalone files only, run `python3 scripts/distribution/package.py --verify`.
It compares two clean builds and tests the CLI and a separate Rust host
offline. It removes any old `rusty-smithy.json`.

For the full distribution including the [executable manifest](#executable-manifest),
also install `uv`, JDK 17, `jq` and Coursier (`coursier` or `export COURSIER=cs`).
The first build may fetch crates, Python dependencies and Smithy CLI 1.71.0.
Run this instead:

```sh
uv run --no-project --with jsonschema==4.26.0 scripts/distribution/test_manifest.py
uv run --no-project --with jsonschema==4.26.0 scripts/distribution/package.py --verify --manifest
```

After either build, [verify the standalone files](#verify-standalone-files)
with `dist="$PWD/rust/target/dist"`. Check the executable manifest only
if you built with `--manifest`. On failure, check the first failed
step, not just the presence of archives left by earlier runs:

| Failure | Where to look |
| --- | --- |
| `stale provider mirror` | Compare the reported path with the [pinned source](#update-provider-pins). Check for a missing or obsolete copy as well as changed bytes. |
| Missing deck, helper or notice | Check `sources`, `check_resources` and `dependency_notices` in [package.py](../../scripts/distribution/package.py) against locked Cargo metadata. |
| Non-reproducible archive or inventory | Compare toolchain, linker and compression tools. The second clean build uses the same snapshot, a fresh target and `--frozen`, then runs the embedding example. Both archives and inventories must match byte for byte. Every standalone file must match the archive; missing and same-length modified copies must fail verification. |
| Version or IDL mismatch | The [offline consumer](../../scripts/distribution/consumer.rs) builds in its own workspace from a copy of the source lockfile and unpacked path dependencies. Compare every shipped IDL with the embedded trait strings and check both crate versions against the CLI. |
| Namespace or offline failure | Check `bwrap --unshare-all --ro-bind / / -- /usr/bin/true`. The [Linux setup](../../.github/actions/setup-linux/action.yml) retries with an AppArmor user namespace rule for `/usr/bin/bwrap` on the temporary runner. A failed retry stops the job. |
| Different generated files | Inspect [test-offline.sh](../../scripts/distribution/test-offline.sh). The archived CLI, standalone CLI without the archive, and separate offline Rust consumer must agree on paths and bytes, including binary data, repeated runs and include edits. Invalid edits must preserve the last good output. |

### Executable manifest

`--manifest` requires `--verify` and x86-64 Linux GNU. Distinguish two checks:

1. [manifest.py](../../scripts/distribution/manifest.py) never runs the CLI.
   It checks the exact command, version, target and asset declarations,
   including hashes and inventory sizes. Both builds must produce identical
   manifests. The [draft v1 schemas](../../scripts/distribution/schemas/v1/)
   omit upstream `$id` lines; local file URIs resolve references offline.
   The snapshots use `af5abb5b8b98462e424e75a1e272607395e78afe` as their
   base and include the optional `plugins[].docsDir` declaration.
2. The installation test imports all five declared IDLs into Java Smithy,
   checks one shape from each, then uses the declared arguments in an empty
   output directory under Bubblewrap. Compare the standalone results with
   the archive install after Python, TypeScript and Rust page edits and a
   TypeScript include edit.

For new bundled output, update `BUNDLED_LANGUAGES` in
[assets.py](../../scripts/distribution/assets.py), the
[discovery metadata](#inspect-the-executable-manifest)
and manifest tests together. The source archive uses the same list.

#### Rehearse a plugin guide

The package `documentation` URL and a plugin's `docsDir` are independent.
The default build omits `docsDir`. To test `"docsDir": "docs/http/"` locally,
prepare `docs/http/index.md` in a test checkout. Add `--docs-dir docs/http/`
to the `package.py --verify --manifest` command above. For a
[standalone provider checkout](model-packages.md), pass
`--provider-docs-dir NAME=docs/http/` to `provider_packages.py` with
`--provider-checkout NAME=DIR --verify-only`. Replace `NAME` and `DIR` with
the provider name and checkout path.

The path starts at the publisher repository root at the release commit,
even for an uploaded manifest. Use portable ASCII names separated by `/`.
One trailing `/` is optional and preserved. Staging checks `index.md`,
UTF-8 Markdown and local PNG, JPEG, GIF or WebP images. A missing directory
reports `missing or unsafe docsDir`. The guide stays in the repository;
only the declaration goes into the manifest. Verifying a downloaded package
checks the declaration without opening a source tree.

Declaring `docsDir` confirms permission to redistribute the Markdown and
images with attribution. Review the manifest authors and license and the
rights to all images before opting in.

### Extended checks

After [projecting the fixtures](rust-parity.md#reproduce-the-comparison),
run `scripts/distribution/check-fixtures.sh` from the root. If several archives
exist, pass the trusted Linux CLI tarball as its sole argument. Keep the
matching `.sha256` beside it. The script checks the entire checksum line,
including the filename. Each process sees runtime libraries, distribution,
settings, consumer templates, stdin and output, but no network or toolchain.
The host formats and compares the files. Inspect the printed `Report:`
directory for failing fixtures. `cargo xtask ci` runs this check after packaging.

## Enroll the repository

Before setting `SMITHPLATES_RELEASES_ENABLED` to `true` or creating a
`rust-vX.Y.Z` tag, complete the [release checks](release.md#before-tagging)
and the steps below. Check for inherited organization variables.

1. Confirm with registry maintainers that trusted validation and registration
   workflows are active on the catalog's default branch, `main`. Require
   passing validation for the current `main` commit and verify that issue
   intake for registration requests is enabled. Record the commit and
   validation run. Stop if either workflow is still a template.
2. Confirm the public, non-fork `Smithplates/Smithplates` on GitHub.com
   (repository ID `1259949268`, owner ID `375451887`). Review both action
   pins in `rust-distribution.yml` together. Keep them on the same reviewed
   implementation commit.
3. Enable immutable releases and protect `main`. Restrict `rust-v*` tag
   creation to release maintainers. Use a separate ruleset to block updates
   and deletions without bypass.
4. Create the `plugin-release` and `registry-request` environments. Restrict
   each to `rust-v*` tags, require independent reviewers, prevent self-review
   and disallow bypass. Store `REGISTRY_ISSUE_TOKEN` only in `registry-request`.
   Scope this fine-grained token to the registry repository with **Issues: write**.

## Start a build

- **Rehearsal:** once the workflow is on the default branch, choose
  **Actions → Rust distribution → Run workflow** and select the reviewed
  branch. Every manual run stops at the build evidence, even on a tag.
- **Release:** complete [pre-tag review](release.md#before-tagging) and
  [enrollment](#enroll-the-repository). Check that `rust/generator/Cargo.toml`
  and `rust/traits/Cargo.toml` declare the same numeric `X.Y.Z`. With approval,
  set the repository variable `SMITHPLATES_RELEASES_ENABLED` to `true`.
  Confirm the approved commit appears in the first-parent history of `main`.
  A release maintainer creates an annotated `rust-vX.Y.Z` tag on that
  commit and pushes **only that tag**. For example,
  `rust-v0.1.0` requires `0.1.0`. Reserve `vX.Y.Z` for Maven releases through
  [v0.12.1](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1).

The workflow checks the checkout against the event commit, then checks
protection and exact version on tag runs, including manual runs on tags.
Push runs serialize by tag. Only the first attempt of a new protected
tag push can publish or request registration.

## Download and verify

1. Open the **Rust distribution** run after `package` succeeds. Match
   repository, ref and full commit SHA to the approved revision. Sign in
   and download `smithplates-X.Y.Z-linux-x86_64-<commit SHA>` before it
   expires. Extract the ZIP into an empty `download/` directory. Do not run
   its contents yet.
2. In that directory, substitute the release version:

   ```sh
   dist="$PWD"
   base=smithplates-0.1.0
   sha256sum --check --strict "$base-x86_64-unknown-linux-gnu.tar.gz.sha256" \
     "$base-src.tar.gz.sha256"
   sha256sum "$base-x86_64-unknown-linux-gnu.tar.gz" "$base-src.tar.gz"
   sha256sum smithplates-assets.json rusty-smithy.json
   ```

3. Require `OK` for both archives. Compare the filenames and all four
   digests with **Verify release files and record digests** in the trusted
   run. Stop on any mismatch. A checksum shipped alongside a file cannot
   establish its origin. See [verify and unpack](../usage/rust-install.md#verify-and-unpack).

### Verify standalone files

Use `dist` from the [local build](#check-the-build) or the
[verified download](#download-and-verify). Use the build evidence ZIP for
its inventory. From the trusted checkout of the same commit,
check the version, target, filenames, sizes and SHA-256 digests. Replace
`0.1.0` with the version in both crate manifests:

```sh
python3 scripts/distribution/assets.py "$dist" 0.1.0 x86_64-unknown-linux-gnu
```

Require `Standalone CLI and five IDLs verified.` For a local `--verify`
build without `--manifest`, skip to installation below.

For a **Rust distribution** download or a local `--verify --manifest`
build, also run this check. A missing manifest is an error in either case:

```sh
uv run --no-project --with jsonschema==4.26.0 scripts/distribution/manifest.py \
  "$dist" 0.1.0 x86_64-unknown-linux-gnu
```

Require `Manifest, CLI and five IDLs verified.` before running the executable.
To restore execute permission and install only the verified files, run
from an empty test project in the same shell:

```sh
install -Dm755 "$dist/smithplates-x86_64-unknown-linux-gnu" tools/smithplates
mkdir traits
cp "$dist/smithplates.codegen.http.client-bindings.smithy" \
   "$dist/smithplates.codegen.http.model-policies.smithy" \
   "$dist/smithplates.codegen.http.smithy" \
   "$dist/smithplates.codegen.sql.service.smithy" \
   "$dist/smithplates.codegen.sql.smithy" traits/
./tools/smithplates --version
```

Expect `smithplates 0.1.0` for this version. Use the notices from the
matching binary archive for redistribution.

### Inspect the executable manifest

`rusty-smithy.json` describes a command, not permission to execute it.
Each `asset` has a `sha256`; `smithplates-assets.json` records byte sizes.
`languages` lists `java`, `python`, `rust` and `typescript`; `keywords`
lists `http`, `jpa` and `sql`. `documentation` points to the
[usage guides](../usage/README.md).

Require an exact OS, CPU and ABI match in `plugins[0].targets`. Stop on
`unsupported manifest target: <target>` rather than substituting a binary.
The `smithplates` plugin uses `smithy-run-v1`. Import all five `models`
before projection. This **argument array fragment** uses absolute paths
for the unwrapped settings file and output directory:

```json
["--settings", "{settings}", "--output", "{output}"]
```

Replace each placeholder with one argument. Run the verified executable
without a shell in an empty output directory. Set `SMITHY_ROOT_DIR` to
the project root, send projected JSON on stdin and check stderr and exit status.

## Approve publication and registration

Both jobs use fresh runners in the original tag workflow. Neither checks
out the repository or runs the packaged executable.

1. **`plugin-release`:** confirm the live tag resolves to the approved
   commit. [Verify the tag run](#download-and-verify), including the
   [standalone files and manifest](#verify-standalone-files). Extract
   `smithplates-X.Y.Z-publication-<commit SHA>` into an empty `publication/`
   directory. Require exactly 11 files at its root:
   - `smithplates-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` and its `.sha256`
   - `smithplates-X.Y.Z-src.tar.gz` and its `.sha256`
   - `smithplates-x86_64-unknown-linux-gnu`, the five declared `.smithy`
     files and `rusty-smithy.json`

   Compare with the build evidence from the parent of `download/`:

   ```sh
   test ! -e publication/smithplates-assets.json
   diff -r --exclude=smithplates-assets.json download/ publication/
   ```

   Require both checks to pass before approving. The publisher downloads
   the publication artifact by ID and verifies it. With `contents: write`,
   it creates a draft release, uploads all 11 files and verifies each
   upload against the artifact. The inventory stays in the build evidence.
   Only then does it publish that same release ID. It confirms the release
   is immutable, compares all 11 public files byte for byte and writes the
   release ID, publication time and SHA-256 of `rusty-smithy.json` to the
   `publish` job summary.
2. **`registry-request`:** confirm the tag and release immutability. Compare
   the public release ID, publication time and manifest SHA-256 with the
   `publish` job summary. Download the 11 uploaded assets into an empty
   `public/` directory. Exclude GitHub's automatic source downloads;
   they lack the assembled workspace. Require
   `diff -r publication/ public/` to pass before approving. The job has
   `contents: read` and rechecks the public release using `release-id`,
   `published-at` and `manifest-sha256` from the publisher. Only the issue
   request uses `REGISTRY_ISSUE_TOKEN`. Catalog inclusion requires independent
   approval.

Record the run URL, commit, hashes, release URL and review issue. Reset
`SMITHPLATES_RELEASES_ENABLED` to `false` after the run.

### Recover from a failure

Stop on missing evidence, a mismatch or an ambiguous result. Reject pending
approvals and set `SMITHPLATES_RELEASES_ENABLED` to `false`. Retain the logs
and artifacts. Inspect the live tag and release state before taking action.
Never move the tag or replace assets. Do not rerun or dispatch the workflow:
neither can resume the protected jobs.

- **Draft remains:** leave it unpublished. Record its ID and compare the
  uploaded files with the original publication artifact. Have release
  maintainers review the failure and decide how to resolve the draft.
- **Release is public:** confirm its ID, immutability and all 11 files.
  Check existing review issues and reconcile the verified release with
  registry maintainers before any manual request. For a bad release, review
  a corrected version and obtain fresh approvals for a new tag.
