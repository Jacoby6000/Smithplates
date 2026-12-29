# Measure generation time, memory and installed size

Choose the comparison before running anything. The Java benchmark measures
whole builds. The CLI comparisons start **after** projection. Neither
measures application performance. Check output equivalence before reporting
timings; there is no speed threshold.

| Question | Run | Evidence |
| --- | --- | --- |
| What did a fresh Scala build cost? | `benchmark.py --scala-only` | JVM control, plugin installation and three Petstore workloads |
| How did the packaged generator compare through Java Smithy? | `benchmark.py --archive` | Same-run controls, process-tree RSS, sizes and formatted output comparison |
| Did a Rust change affect generation? | `scale.py` with two binaries | Alternating samples on identical stdin, settings, outputs and diagnostics |
| What does loading Python sources at runtime cost? | `scale.py --template-sources` | One binary, verified renderer edits and paired timings |

## Reproduce

The [Java benchmark](../../scripts/rust-benchmark/benchmark.py) reads
Petstore sources, Python settings, trait IDLs and Ruff configuration from
[v0.12.1, `e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1`](https://github.com/Jacoby6000/Smithplates/tree/e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1).
Use Linux with readable `/proc`, Git containing that commit, Python 3.11.4+,
JDK 17, Coursier (`cs` or `coursier`) and Maven Central access. Run from
the root on a quiet machine. Use at least two samples; three rotates each
paired-build target through every position.

```sh
python3 scripts/rust-benchmark/benchmark.py --scala-only --samples 3
```

**Check archive compatibility first.** `install_rust` requires every
packaged IDL to match the pin byte for byte. The current SQL IDL appends
`sqlManualMigration` definitions after the original 4,267 bytes.
`Release IDL differs from reference` stops the paired run **before timing
generation**, even when the [fixture audit](rust-parity.md#audit-the-references)
passes. To confirm the difference without executing the package, compare
the pin with the matching checkout:

```sh
pin=e0093bbb6ce43dee8ef3a2d6eb9151bb0037e7e1
git show "$pin:modules/smithplates-sql-ir/src/main/resources/META-INF/smithy/smithplates.codegen.sql.smithy" |
  cmp - rust/traits/models/smithplates.codegen.sql.smithy
```

Expect `cmp` to report EOF on the pinned input. Track the
[comparison criteria for extended traits](https://github.com/Jacoby6000/Smithplates/issues/178).
Do not strip the extension,
repack a binary or substitute CLI-only timings for a release comparison.

For a historical replay, use a trusted archive with the original IDLs, GNU
tar, gzip and exactly Ruff 0.15.16 on `PATH`. To build a comparison archive,
use a separate checkout with matching inputs (the original benchmark
landed at `f79044ae`) and its pinned toolchain. Build once outside the
samples. A rebuild is a new measurement; record its own digest.

```sh
python3 -B scripts/rust-benchmark/test_benchmark.py
python3 scripts/rust-dist/package.py
host=$(cd rust && rustc --print host-tuple)
python3 scripts/rust-benchmark/benchmark.py --samples 3 \
  --archive "rust/target/dist/smithplates-0.1.0-$host.tar.gz"
```

For an existing archive, skip packaging and supply its verified path to
`--archive`. The script extracts and executes it. Keep its producing
revision and [verification record](rust-distribution.md#download-and-verify);
`results.json` identifies the driver's checkout, not the archive's origin.

### Read the Java report

Use the printed `Results: rust/target/benchmark/run.*/` directory. Keep
`results.json`, configurations, logs and manifests together.

1. **No report:** inspect `scala/build.log`, `scala/smithy-lock.json` and
   `rust/build.log`. Installation precedes the first report write. Check
   the lock digest below, renderer classes and archive IDLs.
2. **Missing summary:** inspect `<case>-<target>-<round>/build.log`,
   `out/` and `manifest.json`. Every sample must succeed, produce files and
   repeat the same raw hashes within its row. A changed Maven cache count
   or byte total also fails the run.
3. **Output mismatch:** check `comparison` for `missing`, `extra` and
   `changed` paths. Compare round one's `normalized/` copies and `ruff.log`.
   Ruff `check --fix-only` and `format` can remove unused imports; check
   raw output too. SQL stays byte-exact. Require empty difference lists
   for all three cases and exit zero. Run [execution checks](rust-parity.md)
   separately.
4. **Report timings:** retain platform, tool versions, archive and binary
   SHA-256, sizes, individual observations and min/median/max. Report load
   and interrupted rounds. Compare targets within one run, not across JDKs.

Use fresh `com.jacoby6000:smithplates-plugin:0.12.1` output as the reference.
The pin tracks 103 files under `src/generated`, `db/migrations`,
`tests/petstore` and `tests/conftest.py`. The plugin also emits `bindings.py`,
`body_validation.py`, `client_auth.py` and `server_auth.py` under
`src/generated/smithplates/codegen/http/`.

## Measurement boundaries

- **Workload:** `http` uses `petstore/api`, FastAPI and async HTTPX.
  `sql` uses `petstore/db`, SQLite and PostgreSQL. `combined` uses both
  source directories and settings. Keep the original output roots.
- **Control:** Coursier resolves Java Smithy 1.71.0 once, outside timing.
  Each `host` JVM imports five IDLs and runs only `model`. This includes
  startup, assembly, validation and writing JSON to disk. Rust receives
  JSON over stdin. Do not subtract the control from either build.
- **Generation:** each sample starts `java` in a fresh project with empty
  output and warm filesystem caches. Only `--plugin smithplates` runs for
  Scala (locked plugin) and Rust (packaged imports and a `run::smithplates`
  child). Wall time includes process launch through observed exit, plugin
  initialization, serialization and writes. It excludes packaging, formatting,
  comparison and tests.
- **Memory:** the driver reads Linux `VmRSS` for the JVM and descendants,
  finding children through every thread and waiting 2 ms between scans.
  `tree_kib` is the largest simultaneous sum. Do not add independent
  `host_kib` and `children_kib` peaks. Sampling can miss spikes, count shared
  pages twice or lag under load. The driver, Coursier, compiler and packager
  sit outside this tree.
- **Install:** `smithy lock` starts with an empty private Maven cache.
  Download bytes count JARs, POMs and checksums, not transport overhead;
  installed bytes include resolver metadata. Match host duplicates by name
  and digest. Both renderer JARs must contain precompiled Scalate classes.
  Rust counts the compressed archive and local extraction of the executable,
  IDLs and licenses. Compare file lengths, not allocated blocks. Only Maven
  times a network transfer.

## Compare Rust CLI revisions

Build each revision in its own worktree with the same toolchain. From each
`rust/` run `cargo build --locked --release --bin smithplates`. Set `BASE`
to the absolute path of the older `target/release/smithplates`. From the
candidate root:

```sh
python3 -B scripts/rust-benchmark/test_scale.py
for n in 300 600 1000; do
  python3 scripts/rust-benchmark/scale.py "$BASE" rust/target/release/smithplates \
    --operations "$n" --groups 12 --samples 5
done
```

[scale.py](../../scripts/rust-benchmark/scale.py) sends projected JSON for
FastAPI and HTTPX, with distinct constrained inputs and responses per POST.
For a saved projection, replace `--operations` and `--groups` with
`--model model.json --settings settings.json`. Run where relative template
paths resolve.

Each timed process reads stdin, validates, plans, renders and writes to
an empty directory. The script discards one warm-up pair and alternates
order. It checks every run against the first baseline, including stdout,
stderr, relative paths and bytes. On `output differs`, inspect the listed
paths with the same inputs outside the temporary directories. Save the
JSON printed to stdout: `samples_ns`, `median_ns`, binary, input and
manifest hashes. `speedup` divides the two medians.

## Compare bundled and runtime Python sources

Use one release binary and its matching [page sources](../usage/rust-custom-templates.md#edit-renderer-sources).
Choose an available CPU instead of `6` if necessary. From the root:

```sh
taskset -c 6 python3 scripts/rust-benchmark/scale.py rust/target/release/smithplates \
  --template-sources rust/generator/templates --operations 1000 --groups 12 --samples 16
```

For Petstore, set `RUN` to a **completed paired** Java run. A Scala-only or
failed installation has no `*-rust-1/settings.json`.

```sh
for case in http sql combined; do
  taskset -c 6 python3 scripts/rust-benchmark/scale.py rust/target/release/smithplates \
    --template-sources rust/generator/templates --samples 48 \
    --model "$RUN/$case-host-1/out/source/model/model.json" \
    --settings "$RUN/$case-rust-1/settings.json"
done
```

`Missing runtime template edit` means the untimed probe could not find a
marker from a disposable source edit. Check that the workload emits the
selected FastAPI, HTTPX, operation binding, model and SQL protocol pages,
plus a repository method and transaction helper for enabled dialects.
Avoid static-only output and protected HTTP services for this probe.

Timed runs use unchanged sources. Keep the source hashes for all seven
Python directories, even unused pages. Both modes share typed views,
planning, static assets, DDL and repository assembly. Runtime mode loads,
checks and interprets pages in process, reusing checked programs for one
generation, not cached output. `runtime_over_bundled` is the **median of
pairwise ratios**, not the ratio of medians.

## Recorded Scala baseline, 2026-12-26

Historical `--scala-only --samples 3`: Linux 6.18.67 x86-64, 16 logical
CPUs, OpenJDK 17.0.15+6, Smithy 1.71.0, Coursier 2.1.14, Python 3.14.10,
concurrent builds. All 18 invocations passed with stable raw manifests per
row. Cells show wall ms / sampled process-tree peak KiB, with independent
medians.

| Case | Files / bytes | Sample 1 | Sample 2 | Sample 3 | Median |
| --- | ---: | ---: | ---: | ---: | ---: |
| HTTP host | 1 / 80,830 | 1917.22 / 141808 | 1986.78 / 138696 | 2351.31 / 122380 | 1986.78 / 138696 |
| HTTP Scala | 77 / 79,031 | 5533.74 / 272532 | 7189.83 / 280748 | 9539.88 / 269360 | 7189.83 / 272532 |
| SQL host | 1 / 65,496 | 1502.30 / 119404 | 2529.97 / 115400 | 2061.88 / 131904 | 2061.88 / 119404 |
| SQL Scala | 30 / 109,287 | 6260.43 / 284240 | 8428.02 / 285608 | 9132.20 / 279880 | 8428.02 / 284240 |
| Combined host | 1 / 106,369 | 2012.48 / 138720 | 2787.19 / 133236 | 2326.83 / 136912 | 2326.83 / 136912 |
| Combined Scala | 107 / 188,318 | 12971.33 / 289868 | 12308.87 / 293456 | 10001.94 / 315680 | 12308.87 / 293456 |

Cold install: 27,858.12 ms, 165,748 KiB peak, 250 files downloaded
(55,309,178 bytes), 321 installed (55,326,091 bytes). Generation left
cache count and size unchanged.

| Component | Files | Bytes |
| --- | ---: | ---: |
| Shared JDK tree, counting symlink targets at each path | 445 | 543,428,977 |
| Shared Smithy CLI classpath | 6 | 6,518,878 |
| Scala resolved JARs | 54 | 55,040,315 |
| Of those, duplicates on the shared classpath | 4 | 1,788,801 |
| Plugin JARs beyond the host | 50 | 53,251,514 |

Precompiled classes: 284 HTTP, 166 SQL. `smithy-lock.json` SHA-256:
`30a7e83b21164e0a0b3df67c21a6c2b2db3d950433ba466dc6c211cb71f859d9`.

## Paired run, 2026-12-26

Linux x86-64, 16 available CPUs, JDK 25.0.5.1 and Rust 1.100.1. Three
fresh Java builds per cell produced stable manifests. After Ruff, all 77
HTTP, 30 SQL and 107 combined files matched without missing or extra paths.
These are median ms / median peak process-tree KiB for this run only.

| Case | Host only | Scala | Rust via `run::` | Scala / Rust time |
| --- | ---: | ---: | ---: | ---: |
| HTTP | 3094 / 302668 | 11997 / 369732 | 2793 / 367924 | 4.3× |
| SQL | 2353 / 315312 | 12898 / 396868 | 2648 / 305864 | 4.9× |
| Combined | 2691 / 341304 | 16331 / 387848 | 2588 / 341824 | 6.3× |

The JVM accounted for most `run::` memory. The combined Rust child peaked
at 8,152 KiB in the median sample. Other builds ran concurrently. A session
restart interrupted round three; the run retained completed observations
and resumed only the remaining samples. Raw samples, in order:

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

Maven installed 55,326,091 bytes in 21.33 s including downloads. Local
extraction installed 7,564,126 bytes in 0.10 s from a 2,256,801-byte Linux
archive, SHA-256 `37f5b5afd4069a612bea41c3e89d34b1d6561bac451ebb6040eb8220972fea17`.
These install times cover different work.

## Recorded CLI comparisons

Both studies used Linux x86-64, Core Ultra 9 285H and Rust 1.100.1. They
exclude Java assembly. Do not extrapolate the ratios to complete builds.

### Request analysis

`689ccbb8` traversed all operations per model. `3c48370e` shared request
analysis within one output selection. Five runs per revision, `taskset -c 13`,
median ms, using saved Java Petstore inputs and synthetic POSTs:

| Workload | Files | `689ccbb8` | `3c48370e` | Baseline / candidate |
| --- | ---: | ---: | ---: | ---: |
| Petstore HTTP | 77 | 17.64 | 14.38 | 1.23× |
| Petstore SQL | 30 | 11.39 | 9.93 | 1.15× |
| Petstore combined | 107 | 24.32 | 18.76 | 1.30× |
| 300 operations | 657 | 1,175 | 120 | 9.77× |
| 600 operations | 1,257 | 7,836 | 252 | 31.14× |
| 1,000 operations | 2,057 | 30,983 | 457 | 67.79× |

Other builds ran concurrently. At 1,000 operations the baseline ranged
from 26.1 to 35.8 s and the candidate from 416 to 583 ms.

### Runtime sources

`b57f0857`, median ms, 48 pairs per Petstore case and 16 per synthetic case:

| Workload | Files | Bundled | Runtime | Paired ratio |
| --- | ---: | ---: | ---: | ---: |
| Petstore HTTP | 77 | 13.93 | 21.87 | 1.58× |
| Petstore SQL | 30 | 10.10 | 13.59 | 1.34× |
| Petstore combined | 107 | 19.38 | 30.67 | 1.58× |
| 300 POST operations | 657 | 108.11 | 125.38 | 1.17× |
| 1,000 POST operations | 2,057 | 402.58 | 442.55 | 1.10× |

A second 16-pair run during concurrent builds measured 1.61×, 1.37×,
1.52×, 1.04× and 1.06× in row order. Both runs matched paths, bytes and
diagnostics.

At 1,000 operations a separate three-way test used one warm-up and all six
execution orders over six rounds. Medians: `689ccbb8` 28,722 ms, `b57f0857`
bundled 470 ms, runtime 499 ms. Median within-round original/bundled and
original/runtime ratios were 62.23× and 57.53×. All 2,057 files and both
diagnostic streams matched.

For 300 operations, Callgrind counted 401.13 million CLI instructions:
19.94 million loading and checking pages (`external::compile`), 29.65
million interpreting them (`external::execute`). Parsing alone accounted
for 183.42 million in a development build that rechecked every artifact,
15.73 million with program reuse. Counts exclude kernel time and disk waits.
