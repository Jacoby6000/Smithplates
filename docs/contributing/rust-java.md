# Check Java Smithy assembly and CLI output

Use this matrix to find out whether stock Smithy accepts a fixture and
whether `run::generated` produces the same bytes as a direct CLI call.
Unlike the [historical fixture replay](rust-parity.md#reproduce-the-comparison),
these builds keep validation on. They need neither a Smithplates JAR nor
precomputed projections.

## Run

Use Git, Python 3.10+, Java Smithy CLI **1.71.0**, `uv` for the locked
Python formatter and `rustfmt` from the [client harness toolchain](../../language-test-harnesses/rust/rust-toolchain.toml).
From the root:

```sh
(cd rust && cargo build --locked --bin smithplates)
scripts/java/smoke.py
scripts/java/smoke.py --variants
```

The default executables are `smithy` on `PATH` and
`rust/target/debug/smithplates`. To isolate a failure, pass exact names or
quoted globs. Relative paths start at the repository root. Each glob must
match; overlapping globs run a case once.

```sh
SMITHY_BIN=/path/to/smithy SMITHPLATES_BIN=rust/target/release/smithplates \
  scripts/java/smoke.py 'typescript/*' 'rust/*'
scripts/java/smoke.py python/http-httpx2-auth-client-api
scripts/java/smoke.py --variants '*/*websocket*'
```

## Read the report

Keep the summary and `Report:` directory from **each** command. These are
expected counts, not evidence that the current checkout passed:

| Inputs | PASS | COLLISION | INVALID | FAIL | Files in successful trees |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original 55 at [v0.12.1](rust-parity.md) | 29 | 1 | 25 | 0 | 611 tracked |
| Current 58, no filter | 32 | 1 | 25 | 0 | 644 tracked |
| `--variants` only | 25 | 0 | 0 | 0 | 443 in the recorded comparison; no Scala goldens |

`cargo xtask ci` runs the two commands concurrently. Each matrix runs one
fixture at a time, with its own report, temporary Python environment and
Ruff cache. Look for `Ordinary:` and `Variants:` in the log. Verification
waits for both and fails if either command fails.

The original successes were 25 Python, three TypeScript and one Rust
fixture. Discovery now adds `java/sql-entities` (4 files),
`python/sql-migration-engine` (15) and `python/sql-uuid` (14). The
1,083-file [full comparison](rust-parity.md#reproduce-the-comparison) also
generates from the 25 models that stock Smithy rejects.

For a `FAIL`, open `rust/target/rust-java/run.*/<language>/<fixture>/`
from the printed path. Find the first broken check:

1. **Assembly:** inspect `smithy.log` and `smithy-build.json`. The `source`
   projection uses the fixture's `smithy/`, the five [IDL imports](../../rust/traits/models/)
   and the default `sendPrelude: false`. `settings.json` unwraps
   `plugins.smithplates` and selects the same consumer ports as
   [project.sh](../../scripts/parity/project.sh). An `INVALID` requires
   nonzero exit, only the [recorded validator](../../scripts/java/invalid.txt)
   among errors and dangers, and neither projected JSON nor generated
   directory. Unexpected acceptance also fails.
2. **Invocation:** the script feeds `build/source/model/model.json` from
   that build to the CLI. Compare `standalone/` with `build/source/generated/`
   via `standalone.log` and `standalone.diff`. Paths and raw bytes must
   match before formatting. For `python/http-additional-templates-path-collision`,
   both commands must instead exit nonzero with `Duplicate resolved output path`
   and leave no files. This is `COLLISION`, not a validation failure.
3. **Regression:** for ordinary successes, inspect `formatted/`, `golden.diff`,
   `ruff-*.log` and `rustfmt.log`. The script applies the [fixture formatters](rust-parity.md#reproduce-the-comparison)
   and [reviewed Python typing changes](rust-parity.md#python-http-typing-changes)
   against tracked `expected/` files. Compare TypeScript, Java and other
   unformatted files byte for byte. A symlink, formatter error or missing,
   extra or changed file fails the run.

## Validated variants

`--variants` selects only [invalid.txt](../../scripts/java/invalid.txt).
The [builder](../../scripts/java/variants.py) writes `variant.smithy`
in `rust/target/rust-java/variants.*/<language>/<fixture>/`, leaving the
originals and goldens intact. Check assembly and raw CLI equality as above.
Then inspect the projected shapes and generated APIs below instead of
looking for a golden diff. These changes alter the contract.

### SQL results

Across 19 SQL fixtures, replace 30 scalar operation results with inline
structures. Check the required member, dataclass, protocol and both SQLite
and PostgreSQL signatures and return expressions.

| Original | Valid output | What callers read |
| --- | --- | --- |
| `output: String` (17 inserts) | `output := { @required id: String }` | `result.id` on e.g. `CreateFlagOutput` is a `uuid.UUID` from the `@sqlAutoUuid` column. |
| `output: Boolean` (13 updates and deletes) | `output := { @required changed: Boolean }` | Test `result.changed` on e.g. `UpdateFlagOutput`. Testing the wrapper loses a false result. |

### WebSocket frames

In Python and TypeScript, wrap the `ChatStream` input as
`input := { @required message: ClientMessage }`. All three operations use
`output: ServerFrame` with `structure ServerFrame { @required message: ServerMessage }`.
Send `ChatStreamInput.message` and read `ServerFrame.message`:
`{"welcome":{"message":"hello"}}` becomes
`{"message":{"welcome":{"message":"hello"}}}`. Keep path labels, the
separate send input and REST `GET /rooms` unchanged.

Check `unsuppressed.csv` first. Smithy treats unbound GET inputs as payloads;
the generator sends them as frames after upgrade. Validation of
`unsuppressed.smithy` must report exactly two `HttpMethodSemantics.UnexpectedPayload`
dangers, on `ChatStream` and `SendRoomMessage`. Only those operations get
`@suppress(["HttpMethodSemantics.UnexpectedPayload"])`. The label-only
watch needs none. Keep `MissingReadonlyTrait` warnings visible in `smithy.log`.

### HTTP controls

- **Collections:** keep `PackageDetails.weightKg: Float` and `@length(min: 1)`.
  Remove `@uniqueItems` only from `Packages`, which reaches the float.
  Duplicates now pass there; `Labels` still requires uniqueness.
- **Timestamps:** move `@timestampFormat("http-date")` from the list-valued
  field to `TimestampList$member`. Check HTTP-date formatting on every
  repeated `window` value and scalar `if-modified-since` in HTTPX.
- **Status:** both asset content GET routes, including the nested resource,
  return `200` with `Location`. They do not redirect. Use the
  [historical replay](rust-parity.md#reproduce-the-comparison) for `302`.
