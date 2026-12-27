# Benchmark fresh Petstore generation

The [benchmark](../../scripts/rust-benchmark/benchmark.py) compares the published
Scala plugin `com.jacoby6000:smithplates-plugin:0.12.1` with a packaged Rust
release through Java Smithy 1.71.0. It reads the Python Petstore build settings,
API, database, trait models and Ruff config from Git at
[`v0.12.1` (`e0093bbb`)](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1).

## Reproduce

Use Linux with readable `/proc`, Python 3.11.4+, Git with the pinned commit,
JDK 17 (`java`), Coursier (`cs`) and Maven Central access. Run from the
repository root. Each invocation creates `rust/target/benchmark/run.*/`.

```bash
python3 scripts/rust-benchmark/benchmark.py --scala-only --samples 3
```

For the paired run, also install GNU tar, gzip, Ruff 0.15.16 and the workspace
Rust toolchain. Build the release once outside the timed samples. Use only a
trusted archive: the benchmark extracts and executes its binary.

```bash
python3 -B scripts/rust-benchmark/test_benchmark.py
python3 scripts/rust-dist/package.py
host=$(cd rust && rustc --print host-tuple)
python3 scripts/rust-benchmark/benchmark.py --samples 3 \
  --archive "rust/target/dist/smithplates-0.1.0-$host.tar.gz"
```

`results.json` records the platform, versions, distribution sizes, per-sample
measurements and min/median/max. Each sample directory contains its build
configuration, `build.log`, raw outputs and a SHA-256 manifest. See
`scala/smithy-lock.json` for the resolved plugin graph. Use a quiet machine
and compare both targets in the same run. There is no performance threshold.

## Measurement boundaries

- **Cases:** `http` selects `petstore/api` with FastAPI and async HTTPX;
  `sql` selects `petstore/db` with SQLite and PostgreSQL; `combined` includes
  both settings and source directories. All use the original output roots.
- **Host:** Coursier resolves the shared Java Smithy CLI classpath once,
  outside the timer. Each sample starts `java` directly. The `host` control
  imports the five trait IDLs and runs just Smithy's `model` plugin. This
  estimates JVM startup, assembly, validation and JSON serialization costs.
  It writes a file; the Rust workflow sends JSON over stdin. Do not subtract
  control timings from generator timings.
- **Install:** `smithy lock` resolves the published graph into an empty private
  Maven cache. Both renderer JARs must contain precompiled Scalate classes.
  Download bytes count JARs, POMs and checksum files, excluding transport
  overhead. Installed bytes count all cache files, including resolver metadata.
  Host JAR duplicates are identified by name and SHA-256. Rust download size
  is the compressed archive; installation measures local extraction, including
  the executable, IDLs and licenses. No Rust network transfer is timed.
  These one-time timings cover different work. Sizes use file lengths.
- **Generation:** every sample gets a fresh JVM, project and output directory.
  Scala loads its installed plugin via the lock file. Rust imports the packaged
  IDLs and launches a fresh `run::smithplates` child. Both select only
  `--plugin smithplates`. Target order rotates each round; filesystem caches
  stay warm. Wall time runs from process launch to observed exit, including
  serialization, plugin initialization and output writes. Packaging,
  formatting, comparisons and downstream application tests are outside it.
- **Memory:** the Python driver samples Linux `VmRSS` across the JVM and its
  descendants, enumerating children of every thread with 2 ms between scans.
  `tree_kib` is the largest sum observed in one scan. `host_kib` and
  `children_kib` are independent maxima. Short peaks can be missed, shared
  pages counted twice and scans delayed by load. The driver, Coursier, compiler
  and package builder are outside the generation process tree.
- **Equivalence:** failed, empty or inconsistent repeated outputs receive no
  summary. The paired run compares all paths and bytes on copies of the first
  stable outputs after `ruff check --fix-only` and `ruff format`. Safe fixes
  can remove unused imports. SQL stays byte-exact. Differences or failed
  samples produce a nonzero exit. Inspect `comparison`, `normalized/` and
  `ruff.log`. This checks generated text; see [parity](rust-parity.md) for
  execution tests.

Use a fresh Scala tree as the comparison reference. The pinned Python example
checks in 103 files under `src/generated`, `db/migrations`, `tests/petstore`
and `tests/conftest.py`. The published plugin also emits `bindings.py`,
`body_validation.py`, `client_auth.py` and `server_auth.py` under
`src/generated/smithplates/codegen/http/`.

## Recorded Scala baseline, 2026-12-26

`--scala-only --samples 3` ran on Linux 6.18.67 x86-64, 16 logical CPUs,
OpenJDK 17.0.15+6, Smithy 1.71.0, Coursier 2.1.14 and Python 3.14.10. The
machine had concurrent build activity. Each sample shows wall milliseconds /
sampled peak RSS in KiB. The last column gives the two independent medians.
All 18 invocations succeeded. Repeated raw manifests matched within each row.

| Case | Files / bytes | Sample 1 | Sample 2 | Sample 3 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| HTTP host | 1 / 80,830 | 1917.22 / 141808 | 1986.78 / 138696 | 2351.31 / 122380 | 1986.78 / 138696 |
| HTTP Scala | 77 / 79,031 | 5533.74 / 272532 | 7189.83 / 280748 | 9539.88 / 269360 | 7189.83 / 272532 |
| SQL host | 1 / 65,496 | 1502.30 / 119404 | 2529.97 / 115400 | 2061.88 / 131904 | 2061.88 / 119404 |
| SQL Scala | 30 / 109,287 | 6260.43 / 284240 | 8428.02 / 285608 | 9132.20 / 279880 | 8428.02 / 284240 |
| Combined host | 1 / 106,369 | 2012.48 / 138720 | 2787.19 / 133236 | 2326.83 / 136912 | 2326.83 / 136912 |
| Combined Scala | 107 / 188,318 | 12971.33 / 289868 | 12308.87 / 293456 | 10001.94 / 315680 | 12308.87 / 293456 |

The empty-cache install took 27,858.12 ms and peaked at 165,748 KiB. Maven
downloaded 250 files (55,309,178 bytes); the installed cache held 321 files
(55,326,091 bytes). Cache count and size stayed constant through generation.

| Component | Files | Bytes |
| --- | ---: | ---: |
| Shared JDK tree, including symlink targets at each file path | 445 | 543,428,977 |
| Shared Smithy CLI classpath | 6 | 6,518,878 |
| Scala resolved JARs | 54 | 55,040,315 |
| Of those, duplicates on the shared classpath | 4 | 1,788,801 |
| Plugin JARs beyond the host | 50 | 53,251,514 |

The HTTP and SQL renderers contained 284 and 166 precompiled classes,
respectively. The generated `smithy-lock.json` SHA-256 was
`30a7e83b21164e0a0b3df67c21a6c2b2db3d950433ba466dc6c211cb71f859d9`.

## Compare Rust CLI revisions

Build the two revisions in separate worktrees with the same toolchain.
From each worktree's `rust/` directory run
`cargo build --locked --release --bin smithplates`. Set `BASE` to the
absolute path to the older `target/release/smithplates`. From the candidate
repository root:

```sh
for n in 300 600 1000; do
  python3 scripts/rust-benchmark/scale.py "$BASE" rust/target/release/smithplates \
    --operations "$n" --groups 12 --samples 5
done
```

The script sends a projected JSON AST to stdin. Each POST has a distinct
constrained input and response. It generates Python FastAPI and HTTPX together.
For a saved projection, replace `--operations` and `--groups` with
`--model model.json --settings settings.json`. Run from the project root for
relative template paths.

Each sample starts a fresh process and publishes into a fresh empty directory.
The timer includes reading stdin, validation, planning, rendering and writes.
One warm-up pair is discarded. Sample order alternates. Every run checks
relative paths, file bytes, stdout and stderr against the first baseline run.
The report includes individual timings and binary, input and output hashes.
Model assembly and projection happen outside this measurement.

Linux x86-64, Core Ultra 9 285H, `taskset -c 13`, Rust 1.100.1. Median
milliseconds from five runs per revision. Petstore uses the saved `*-host-1`
model and `*-rust-1` settings from the Java benchmark below.

| Workload | Files | `689ccbb8` | `3c48370e` | Speedup |
| --- | ---: | ---: | ---: | ---: |
| Petstore HTTP | 77 | 17.64 | 14.38 | 1.23× |
| Petstore SQL | 30 | 11.39 | 9.93 | 1.15× |
| Petstore combined | 107 | 24.32 | 18.76 | 1.30× |
| 300 operations | 657 | 1,175 | 120 | 9.77× |
| 600 operations | 1,257 | 7,836 | 252 | 31.14× |
| 1,000 operations | 2,057 | 30,983 | 457 | 67.79× |

Request analysis used to traverse all operations for each model. The new
implementation shares that analysis within a single output selection. Larger
models benefit most. Other builds ran concurrently. At 1,000 operations the
baseline ranged from 26.1 to 35.8 seconds and the candidate from 416 to 583 ms.
These timings do not predict the speedup of a complete Java Smithy build.

## Compare bundled and runtime Python sources

Use one release executable and its matching [page sources](../usage/rust-custom-templates.md#edit-the-python-template-sources).
Run from the repository root:

```sh
python3 -B scripts/rust-benchmark/test_scale.py
taskset -c 6 python3 scripts/rust-benchmark/scale.py rust/target/release/smithplates \
  --template-sources rust/generator/templates --operations 1000 --groups 12 --samples 16
```

For Petstore, set `RUN` to the paired Java benchmark directory above:

```sh
for case in http sql combined; do
  taskset -c 6 python3 scripts/rust-benchmark/scale.py rust/target/release/smithplates \
    --template-sources rust/generator/templates --samples 48 \
    --model "$RUN/$case-host-1/out/source/model/model.json" \
    --settings "$RUN/$case-rust-1/settings.json"
done
```

Before timing, the script edits disposable copies and requires markers
from each selected renderer: FastAPI, HTTPX, operation bindings, models
and SQL protocols. With SQL dialects enabled, it also checks a repository
method and each dialect's transaction helper. Use workloads that emit
those pages. Static-only outputs and protected HTTP services cannot run
the edit probe. The timed runs use the unmodified files. The source manifest
covers all seven Python template directories, including unused pages.

Both modes use the same typed Rust views, output plan, static deck assets,
DDL and repository assembly. Runtime mode loads, checks and interprets each
selected page in process. Checked programs live for one generation; each
render binds new values. No generated files are cached.

Linux x86-64, Core Ultra 9 285H, Rust 1.100.1, `b57f0857`, 48 paired samples
for Petstore and 16 for scaled workloads. Times are medians in milliseconds.
The ratio is the median of per-pair runtime time divided by bundled time.
It can differ from dividing the two medians.

| Workload | Files | Bundled | Runtime | Paired ratio |
| --- | ---: | ---: | ---: | ---: |
| Petstore HTTP | 77 | 13.93 | 21.87 | 1.58× |
| Petstore SQL | 30 | 10.10 | 13.59 | 1.34× |
| Petstore combined | 107 | 19.38 | 30.67 | 1.58× |
| 300 POST operations | 657 | 108.11 | 125.38 | 1.17× |
| 1,000 POST operations | 2,057 | 402.58 | 442.55 | 1.10× |

The fixed parsing cost matters most for small projects. Timings vary
with machine load: a separate 16-pair run during other builds measured
1.61×, 1.37×, 1.52×, 1.04× and 1.06× respectively. All paths, bytes and
diagnostics matched in both runs.

To check the overall speedup at 1,000 operations, a separate run compared
the original Rust CLI (`689ccbb8`) with both modes of `b57f0857`. After
one warmup, the six rounds used all six possible execution orders. Median
times were 28,722 ms for the original, 470 ms bundled and 499 ms with
runtime sources. Median within-round speedups were 62.23× and 57.53×.
All 2,057 files and both diagnostic streams matched.

On the 300-operation runtime case, Callgrind attributed 19.94 million
instructions to loading and checking pages (`external::compile`) and 29.65
million to interpretation (`external::execute`), out of 401.13 million for
the whole CLI. Parsing alone fell from 183.42 million instructions in a
development build that rechecked each artifact to 15.73 million with
program reuse. Instruction counts exclude kernel time and disk waits.

## Paired run, 2026-12-26

Three fresh Java Smithy builds per cell, Linux x86-64, 16 available CPUs,
JDK 25.0.5.1, Rust 1.100.1. All manifest hashes were stable across samples.
Ruff-normalized output matched in all three comparisons: 77 HTTP files,
30 SQL files and 107 combined files. No missing or extra files.

| Case | Host only | Scala | Rust via `run::` | Scala / Rust time |
| --- | ---: | ---: | ---: | ---: |
| HTTP | 3094 / 302668 | 11997 / 369732 | 2793 / 367924 | 4.3× |
| SQL | 2353 / 315312 | 12898 / 396868 | 2648 / 305864 | 4.9× |
| Combined | 2691 / 341304 | 16331 / 387848 | 2588 / 341824 | 6.3× |

Cells show median milliseconds / median peak process-tree KiB. The Java
process dominates memory usage for `run::`; the combined Rust child peaked
at 8,152 KiB in the median sample. Other builds ran concurrently and a
session restart interrupted round three. We retained completed observations
and ran only the remaining samples after restart. Host-only timings show
the noise at this scale; avoid subtracting them from generator timings.

The Scala Maven cache occupied 55,326,091 bytes after a 21.33 s cold
install. Unpacking the local 2,256,801-byte Linux archive took 0.10 s
and installed 7,564,126 bytes. Only the Maven measurement includes network
transfer. The measured archive's SHA-256 was
`37f5b5afd4069a612bea41c3e89d34b1d6561bac451ebb6040eb8220972fea17`.

Raw samples in run order, milliseconds / peak process-tree KiB:

| Case | First | Second | Third |
| --- | ---: | ---: | ---: |
| HTTP host | 3950.55 / 302668 | 3094.12 / 294916 | 988.50 / 342260 |
| HTTP Scala | 15345.89 / 357312 | 10863.01 / 373720 | 11997.13 / 369732 |
| HTTP Rust | 3878.95 / 367924 | 2793.24 / 320068 | 1774.20 / 382132 |
| SQL host | 2527.12 / 319336 | 2131.64 / 295668 | 2353.04 / 315312 |
| SQL Scala | 20326.58 / 373196 | 11971.22 / 472692 | 12898.21 / 396868 |
| SQL Rust | 3841.23 / 256904 | 2647.93 / 306828 | 2312.61 / 305864 |
| Combined host | 2691.32 / 341304 | 1754.72 / 358200 | 3690.52 / 330464 |
| Combined Scala | 18233.94 / 381284 | 12621.17 / 487632 | 16331.37 / 387848 |
| Combined Rust | 2587.65 / 334976 | 2313.45 / 341824 | 3797.30 / 343068 |
