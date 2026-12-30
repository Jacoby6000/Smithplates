# Cargo caches in generator CI

Only the [templates job](../../.github/workflows/rust-generator.yml) reuses
compiled Rust dependencies. Pushes to `main` can save a cache after the
fresh harnesses pass. Same-repository pull requests targeting `main` can
restore it. Forks and other targets build cold.

The [helper](../../scripts/ci/cargo_cache.py) keys the client cache by
repository, runner image and architecture, Rust and C toolchains, build
flags, Cargo configuration, locked client project, runners and helper.
It accepts only an exact match. After [staging](../../scripts/parity/stage.py)
checks the comparison and copies the generated files, the helper verifies
the entry's inventory and installs it into a new target.

Cargo 1.101 groups debug artifacts under `debug/build/<package>`. The
helper selects the checksummed crates.io package names from the client
lock, excluding local packages. This leaves out the generated crate, test
binaries, incremental directory, workspace and release builds. A missing
or damaged cache falls back to an empty target. An existing target fails
staging. Compiler and test failures always fail the job.

## Reproduce a client hit

From `rust/`, run `cargo xtask golden 'rust/*'` and set `REPORT` to the
printed absolute report path. From the repository root, run in Bash:

```bash
(
  set -eu
  export CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
  SMITHPLATES_CLIENT_CACHE=$(mktemp -d)
  export SMITHPLATES_CLIENT_CACHE
  trap 'rm -rf "$SMITHPLATES_CLIENT_CACHE"' EXIT
  unset SMITHPLATES_CLIENT_MATCH
  key=$(python3 scripts/ci/cargo_cache.py key)
  time scripts/parity/run-harnesses.sh "$REPORT" rust
  time python3 scripts/ci/cargo_cache.py save "$SMITHPLATES_CLIENT_CACHE" "${key#key=}"
  export SMITHPLATES_CLIENT_MATCH="${key#key=}"
  time scripts/parity/run-harnesses.sh "$REPORT" rust
)
```

Check `logs/rust-run-{linters,tests}.log` under each printed `Harness:`
path. Both runs must check and compile the client and pass all 22 loopback
tests. The hit consumes the disposable cache copy. Run
`python3 -B scripts/ci/test_cargo_cache.py` for invalidation and fallback.

One local Linux x86-64 trial with two CPUs and warm registry downloads:
122.87 s cold, 9.92 s on a hit including 1.11 s to verify and stage 96
dependencies. Preparing 268,636,979 bytes took 1.40 s. Local tar with
Zstandard level 1 took 0.90 s to pack 90,734,821 bytes and 0.43 s to
extract. Hosted transfer time and runner contention can change the result.
