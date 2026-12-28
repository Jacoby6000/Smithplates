# Build and release the Rust distribution

The [Rust distribution workflow](../../.github/workflows/rust-distribution.yml)
uploads one GitHub Actions artifact containing the Linux x86-64 glibc CLI
and Rust source archives, their SHA-256 files, the raw CLI, five trait IDLs,
`smithplates-assets.json` and the dry-run executable manifest `rusty-smithy.json`.
It has read-only repository access and publishes no release or crates.

## Native package dry runs

The [PR workflow](../../.github/workflows/rust-native.yml) checks changes
to packaging, the Rust workspace and bundled resources on same-repository
pull requests. It uses [standard GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
with their installed Python and rustup. Each job builds once from the
unpacked source archive with the pinned toolchain and locked dependencies.

| Runner | Required native host | Standalone file |
| --- | --- | --- |
| `ubuntu-24.04` | `x86_64-unknown-linux-gnu` | `smithplates-x86_64-unknown-linux-gnu` |
| `ubuntu-24.04-arm` | `aarch64-unknown-linux-gnu` | `smithplates-aarch64-unknown-linux-gnu` |
| `macos-15-intel` | `x86_64-apple-darwin` | `smithplates-x86_64-apple-darwin` |
| `macos-15` | `aarch64-apple-darwin` | `smithplates-aarch64-apple-darwin` |
| `windows-2025` | `x86_64-pc-windows-msvc` | `smithplates-x86_64-pc-windows-msvc.exe` |

To test one host locally, substitute its exact tuple below. Use Python
3.11.4+ (`python` on Windows). The tuple must match `rustc --print host-tuple`
in `rust/` and the runner architecture in CI.

```sh
python3 scripts/rust-dist/package.py --smoke aarch64-apple-darwin
```

The test checks all six standalone files against the inventory (version,
target, names, sizes and SHA-256) and the unpacked archive. It runs both
the standalone file and `bin/smithplates` (`bin/smithplates.exe` on Windows)
by absolute path with no toolchain on `PATH`. It checks `--version`, pipes
a projected model to stdin, and checks a bundled client and an edited
custom include. Executable, settings, template and output paths contain
spaces. The job discards the temporary package and uploads nothing.

Only x86-64 Linux has the full offline and reproducibility checks below.
Both upload workflows run the smoke test on those exact bytes during
`--verify`. The manifest permits only that tuple. Linux ARM64 still needs
the full offline job. macOS and Windows need alternatives to Linux
Bubblewrap and ELF dependency discovery. Defer other ABIs and architectures
until native runners and tests are available. A skipped, missing or failed
job provides no support evidence. Before adding any target to the
[support table](../usage/rust-install.md#platform-support), require the
full native checks on the files selected for upload.

## Start a build

- **Manual build:** Once the workflow is on the default branch, open
  **Actions → Rust distribution → Run workflow**. Select a reviewed branch
  and run it. Use this path to test packaging without creating a tag.
- **Version tag:** First configure an active tag ruleset for `rust-v*`.
  Restrict creation to release maintainers and block updates and deletions.
  Check that `rust/generator/Cargo.toml` and `rust/traits/Cargo.toml` both
  declare the same `X.Y.Z` version. Create an annotated `rust-vX.Y.Z` tag
  on the reviewed commit and push that tag. For example, `rust-v0.1.0`
  selects version `0.1.0`. The workflow checks tag protection and the
  exact version, including for manual runs on tags.

Reserve `vX.Y.Z` for historical Maven releases. The final Scala reference is
[v0.12.1](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1).

## Check the build

The job installs the toolchain from `rust/rust-toolchain.toml` on Ubuntu
24.04 and tests Bubblewrap with `--unshare-all`. If the probe fails, it
loads an AppArmor user namespace rule for `/usr/bin/bwrap` on the temporary
runner and repeats the probe. A failed probe stops the build.

To reproduce the full dry run from the repository root, install the
[build requirements](../usage/rust-install.md#build-and-verify-distributions)
plus `uv`, JDK 17, Coursier (`coursier` or set `COURSIER=cs`) and `jq`.
The first run can download Python dependencies and Smithy CLI 1.71.0.

```sh
uv run --no-project --with jsonschema==4.26.0 scripts/rust-dist/test_manifest.py
uv run --no-project --with jsonschema==4.26.0 scripts/rust-dist/package.py --verify --manifest
python3 scripts/rust-dist/assets.py rust/target/dist 0.1.0 x86_64-unknown-linux-gnu
uv run --no-project --with jsonschema==4.26.0 scripts/rust-dist/manifest.py \
  rust/target/dist 0.1.0 x86_64-unknown-linux-gnu
```

Use the version in `rust/generator/Cargo.toml` and the native target.
The packager stages the raw CLI and IDLs from the same bytes used for the
binary archive. It compares two clean builds, checks the six files against
the unpacked archive and tests missing files and same-length edits. The
standalone process runs without the archive mounted. Local and manual
branch dry runs leave tags and published assets untouched.

### Executable manifest

`--manifest` requires `--verify` on `x86_64-unknown-linux-gnu`. Omit it
for the existing archive and standalone checks without Java or JSON Schema
dependencies. Replacing the standalone files without `--manifest` removes
any previous `rusty-smithy.json` from `rust/target/dist/`.
The [manifest verifier](../../scripts/rust-dist/manifest.py)
uses the [draft v1 schemas](../../scripts/rust-dist/schemas/v1/) pinned at
`af5abb5b8b98462e424e75a1e272607395e78afe`. The snapshots omit the upstream
`$id` lines. The verifier assigns local file URIs and resolves references
offline. Update both schemas and the revision together.

The source archive and manifest share `BUNDLED_LANGUAGES` in
[`assets.py`](../../scripts/rust-dist/assets.py). When adding bundled output,
update that list, the [discovery metadata](../usage/rust-install.md#inspect-the-dry-run-manifest)
and the staged manifest tests together.

Both clean builds must produce identical manifests. The verifier checks
the exact command, version, target and asset declarations, rehashes each
file and checks its byte size against the inventory. It never runs the CLI.
The separate installation test imports all five declared IDLs with Java
Smithy and checks a shape from each in the projected JSON. It invokes the
declared arguments in an empty output directory under Bubblewrap and
compares the results with the archive install, including renderer edits for
Python, TypeScript and Rust and a TypeScript include edit.

### Extended checks

See [build requirements and offline checks](../usage/rust-install.md#build-and-verify-distributions).
After [projecting the fixtures](rust-parity.md), run
`scripts/rust-dist/check-fixtures.sh` to compare every fixture using the
installed Linux CLI. Each invocation sees only its runtime libraries,
distribution, settings, consumer template sources, stdin and output directory.
The host formats and compares the files outside the sandbox.
The job recomputes each digest in `rust/target/dist/` and compares the
complete line, including the filename, with its `.sha256` file.

## Download and verify

1. In **Actions → Rust distribution**, open the successful run. Check the
   repository, ref and full commit SHA against the reviewed revision.
2. Under **Artifacts**, download `smithplates-X.Y.Z-linux-x86_64-<commit SHA>`.
   Sign in to GitHub and download before the artifact expires. Extract the
   ZIP into an empty directory.
3. In that directory, substitute the version below and check both archives:

   ```sh
   base=smithplates-0.1.0
   sha256sum --check --strict "$base-x86_64-unknown-linux-gnu.tar.gz.sha256" \
     "$base-src.tar.gz.sha256"
   sha256sum "$base-x86_64-unknown-linux-gnu.tar.gz" "$base-src.tar.gz"
   ```

   Require `OK` for both expected filenames and compare the printed hashes
   with **Verify archive names and SHA-256 digests** in the trusted run.
   The checksum files alone cannot establish who built the archives.
   See [CLI installation](../usage/rust-install.md#verify-and-unpack).
4. [Verify the standalone files](../usage/rust-install.md#verify-standalone-files)
   and compare `sha256sum rusty-smithy.json` with **Verify the executable
   manifest and record its digest** in the same run. Run the `manifest.py`
   command above with the extracted directory in place of `rust/target/dist`.
   The flat files, inventory and manifest are for dry runs only.

## Publish manually

For a release, use the successful run for the protected tag. Confirm the
tag still points to the reviewed commit. In **Releases → Draft a new release**,
select that existing tag and attach the four verified files unchanged:

- `smithplates-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` and its `.sha256`
- `smithplates-X.Y.Z-src.tar.gz` and its `.sha256`

GitHub's automatic source downloads omit the assembled workspace layout.
Include the packaged `-src.tar.gz` even when those links are present.
Record the commit SHA, run URL and archive hashes in the release notes.
Review the draft, publish it, then download the assets and repeat the checks.
