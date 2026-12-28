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
(cd rust && cargo build --locked --bin smithplates)
scripts/rust-java/smoke.py
scripts/rust-java/smoke.py --variants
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

## Validated variants

`--variants` selects the 25 cases in [invalid.txt](../../scripts/rust-java/invalid.txt).
For a focused run, use `scripts/rust-java/smoke.py --variants '*/*websocket*'`.
The [builder](../../scripts/rust-java/variants.py) writes `variant.smithy`
under `rust/target/rust-java/variants.*/<language>/<fixture>/`. It leaves
the original inputs, diagnostics and goldens intact.

Expect `25 PASS, 0 COLLISION, 0 INVALID, 0 FAIL`. Each case runs a validated
`smithy build`, replays its projected model through stdin and compares every
output path and byte before formatting (443 files across the variants).
Separate checks inspect the model and generated APIs. The changed contracts
below have no Scala goldens.

### SQL results

The 19 SQL fixtures contain 30 scalar results. Use inline output structures:

| Original | Replacement | Python caller |
| --- | --- | --- |
| `output: String` (17 inserts) | `output := { @required id: String }` | Read `result.id` as `uuid.UUID` from the `@sqlAutoUuid` column, e.g. on `CreateFlagOutput`. |
| `output: Boolean` (13 updates and deletes) | `output := { @required changed: Boolean }` | Test `result.changed`, e.g. on `UpdateFlagOutput`. Testing the wrapper itself loses the false result. |

The checks cover the required member, dataclass, protocol and both SQLite
and PostgreSQL method signatures and return expressions.

### WebSocket frames

For both Python and TypeScript, `ChatStream` uses
`input := { @required message: ClientMessage }`. All three WebSocket operations
in each fixture use `output: ServerFrame` with
`structure ServerFrame { @required message: ServerMessage }`. Send the union
inside `ChatStreamInput.message` and read `ServerFrame.message` on receipt.
For example, `{"welcome":{"message":"hello"}}` becomes
`{"message":{"welcome":{"message":"hello"}}}`. Path labels, the separate
send operation's input and the REST `GET /rooms` route stay unchanged.

Smithy treats unbound input members as a GET payload. The generator sends
them in frames after the upgrade. Each `unsuppressed.smithy` must first fail
validation with exactly two `HttpMethodSemantics.UnexpectedPayload` dangers:
`ChatStream` and `SendRoomMessage` (see `unsuppressed.csv`). Only these two
operations get `@suppress(["HttpMethodSemantics.UnexpectedPayload"])`.
The label-only watch operation needs no suppression. `MissingReadonlyTrait`
warnings remain visible in `smithy.log`.

### HTTP controls

* Keep `PackageDetails.weightKg: Float` and `@length(min: 1)` on `Packages`.
  Remove `@uniqueItems` only from `Packages`, which reaches the float.
  Duplicate packages are allowed. `Labels` still checks uniqueness.
* Move `@timestampFormat("http-date")` from the member targeting a list to
  `TimestampList$member`. Check that the HTTPX client applies HTTP-date
  formatting to each repeated `window` value and to scalar `if-modified-since`.
* Use `200` with the `Location` header for both asset content GET routes,
  including the nested resource. These controls do not redirect. The
  [historical replay](rust-parity.md#reproduce-the-comparison) covers `302`.
