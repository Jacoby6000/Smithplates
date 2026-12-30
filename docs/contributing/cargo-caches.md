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

The key covers `$CARGO_HOME` (default `~/.cargo`) and the `.cargo`
directories along the staged client's path. Cargo prefers `config` over
`config.toml` in each directory. The key covers each selected file's
contents and location because moving a config can change how Cargo
resolves relative paths. Locations inside the checkout are relative
to its root; external locations are hashed. Configurations with
`include` build cold. The helper always reads and writes the private
harness target, regardless of inherited target or build directories.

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
extract. Changing `RUSTFLAGS` took 107.42 s and recompiled 77 crates.
The hit compiled only the client. All three runs passed the same 22 tests.
Adding `compile_error!` to a disposable copy of the generated client
failed both Clippy and `cargo check` on a hit. Hosted transfer time and
runner contention can change the result.

## Workspace downloads

The workflow leaves workspace downloads uncached. To measure them, run
`python3 -B scripts/ci/measure_downloads.py` from the root with crates.io
access. It uses the package's source snapshot, three empty Cargo homes
and `cargo fetch --locked` for the host. Only `.crate` archives travel
between homes. Each must match the lock's checksum. The script checks
that a stale manifest fails with a warm home, a version change misses
the cache and the checkout's package inputs stay identical.

The cold baseline times only `cargo fetch`. Three local Linux x86-64
runs measured these costs:

| Operation | Timed work | Samples (s) | Median (s) |
| --- | --- | --- | ---: |
| Cold | Fetch into an empty Cargo home | 1.542, 1.483, 1.495 | 1.495 |
| Save | Compute the key and pack 36 archives (7,581,151 bytes) | 0.133, 0.133, 0.156 | 0.133 |
| Hit | Compute the key, restore and verify the archives, then fetch | 1.121, 1.161, 1.168 | 1.161 |
| Changed lock | Compute the key, miss and fetch | 1.620, 1.582, 1.580 | 1.582 |

At those medians, one save and one hit leave
`1.495 - 1.161 - 0.133 = 0.201 s` for hosted transfer and action overhead.
Measure those costs before enabling the cache.

The distribution job always starts in its own checkout with fresh targets
for both builds and the offline consumer.
