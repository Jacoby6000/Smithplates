# Build and release the Rust distribution

The [Rust distribution workflow](../../.github/workflows/rust-distribution.yml)
uploads one GitHub Actions artifact containing the Linux x86-64 glibc CLI
and Rust source archives, their SHA-256 files, the raw CLI, five trait IDLs
and `smithplates-assets.json`.
It has read-only repository access and publishes no release or crates.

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

To reproduce the packaging step from the repository root:

```sh
python3 scripts/rust-dist/package.py --verify
python3 scripts/rust-dist/assets.py rust/target/dist 0.1.0 x86_64-unknown-linux-gnu
```

Use the version in `rust/generator/Cargo.toml` and the native target.
The packager stages the raw CLI and IDLs from the same bytes used for the
binary archive. It compares two clean builds, checks the six files against
the unpacked archive and tests missing files and same-length edits. The
standalone process runs without the archive mounted. Local and manual
branch dry runs leave tags and published assets untouched.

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
   against the inventory digest in the same run. The flat files and JSON
   inventory are for dry runs only.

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
