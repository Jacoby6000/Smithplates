# Smoke-test the Rust generator with Java Smithy

This optional matrix runs the stock Java Smithy CLI against the
[compatibility fixtures](rust-parity.md). Each `run::generated` invocation
uses the Rust executable, the fixture's `smithy/` source and the five
[trait models](../../rust/traits/models/). No Smithplates JAR or precomputed
projection is required.

## Run

Use Python 3.10+, Git, Smithy CLI **1.71.0** and a built `smithplates`
executable. Python comparisons use `uv` and the locked Python harness.
Rust comparisons use `rustfmt` from the harness's Rust 1.93.0 toolchain.

From the repository root:

```sh
scripts/rust-java/smoke.py
```

The defaults are `smithy` on `PATH` and `rust/target/debug/smithplates`.
Override either executable or select one or more quoted fixture globs:

```sh
SMITHY_BIN=/path/to/smithy SMITHPLATES_BIN=rust/target/release/smithplates \
  scripts/rust-java/smoke.py 'typescript/*' 'rust/*'
scripts/rust-java/smoke.py python/http-httpx2-auth-client-api
```

Relative paths start at the repository root. Each glob must match at least
one fixture. Overlapping globs run each case once.

## Read the report

The script prints a fresh `rust/target/rust-java/run.*/` directory. Each
`<language>/<fixture>/` contains `smithy-build.json`, `settings.json` and
`smithy.log`. The source projection uses the default `sendPrelude: false`.
The settings come from the fixture's `plugins.smithplates` object. Consumer
decks use the same external template ports as
[`project.sh`](../../scripts/rust-parity/project.sh).

For a successful generation the script checks two results:

1. It feeds `build/source/model/model.json` from the same Smithy build to
   the standalone executable. `standalone/` and `build/source/generated/`
   must have identical file paths and bytes before formatting. Check
   `standalone.log` and `standalone.diff` for differences.
2. It copies the Java-launched output to `formatted/`, applies the
   [baseline formatter commands](rust-parity.md#reproduce-the-comparison),
   then compares all files against the tracked `expected/` tree with the
   [reviewed Python typing changes](rust-parity.md#python-http-typing-changes). Check
   `golden.diff` and any `ruff-*.log` or `rustfmt.log`. TypeScript and
   nonformatted files are compared byte for byte.

At the [pinned baseline](rust-parity.md), the expected full result is
`29 PASS, 1 COLLISION, 25 INVALID, 0 FAIL`:

| Status | Expected result |
| --- | --- |
| `PASS` | 25 Python, three TypeScript and one Rust tree; 611 tracked files in total. |
| `COLLISION` | `python/http-additional-templates-path-collision` passes Smithy validation. Both generation commands must fail with `Duplicate resolved output path` and write no files. |
| `INVALID` | Smithy rejects a [known input](../../scripts/rust-java/invalid.txt) with its recorded validator before either generation command runs. |
| `FAIL` | Any other outcome, including a changed validation result, formatter error, symlink, or missing, extra or changed file. The matrix exits nonzero. |

The 25 validation exceptions cover primitive SQL results, WebSocket union
bindings, HTTP 302 responses and invalid trait targets. To exercise those
inputs through code generation, use the [test-only baseline projector and
comparator](rust-parity.md#reproduce-the-comparison). The Java matrix keeps
Smithy validation enabled.
