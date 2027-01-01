# Bundled resources and golden tests

This directory contains editable copies of provider resources and the
aggregate fixtures. Change bundled output in the owning generator, then
update its revision, lockfile and copies here together.

| File under `<language>/` | What it controls |
| --- | --- |
| `base_config.json` | Naming and type mappings |
| `src/**/outputs.json` | Artifact IDs, bindings, selection and destination paths. Bundled `.ssp` names are dispatch keys, not Scala templates to edit. |
| Helper files under `src/` | Resources copied verbatim, such as the [HTTP Python telemetry](python/src/http/telemetry/) and [SQL Python telemetry](python/src/db/telemetry/) helpers |
| `tests/<fixture>/` | Smithy inputs, generator settings, expected files and, where present, executable checks |

The [aggregate tests](../rust/generator/src/planner.rs) check the resources
and [template copies](../rust/generator/templates/) against the linked
providers. For project-specific additions, see
[custom templates](../docs/usage/custom-templates.md).

## Compare and update goldens

Run from the repository root with Bash 4+, Git, GNU command-line tools,
Python 3, rustup, a C linker, JDK 17, Coursier (`coursier`) and `jq`.
Python comparison also uses `uv`; Rust comparison uses the
[client toolchain's rustfmt](../language-test-harnesses/rust/rust-toolchain.toml).

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
```

Expect `PASS python/sql-enums` and `0 failed out of 1`. Omit the quoted
pattern to compare every fixture. To execute the generated code too, use
`./validate --target templates` with the [language harness tools](../language-test-harnesses/).

| Fixture collection | Example selector | What it covers |
| --- | --- | --- |
| [Java](java/tests/sql-entities/) | `'java/sql-entities'` | Jakarta Persistence entities |
| [Python](python/tests/) | `'python/http-*'` or `'python/sql-*'` | FastAPI, HTTPX/HTTPX2, SQLite and PostgreSQL |
| [TypeScript](typescript/tests/) | `'typescript/*'` | Fetch, Axios and WebSocket clients |
| [Rust](rust/tests/) | `'rust/http-json-client-api'` | Async reqwest client and serde models |

The script builds the local CLI. [Projection](../scripts/parity/project.sh)
audits the pinned references and assembles **all** `smithy/` models with the
bundled traits, extracting `plugins.smithplates` from each `smithy-build.json`.
The quoted glob limits generation and comparison, not projection. The
[fixture assembler](../scripts/parity/Project.java) disables Smithy
validation for historical cases. Use the [examples](../example/) for
consumer builds.

### Diagnose a difference

Find the printed `Report:` directory. Open `<language>/<fixture>/` there:

1. Check `status` and `stderr` for generation errors. The [Python collision
   case](python/tests/README.md#consumer-decks) deliberately fails.
2. Compare `expected.paths` with `actual.paths` for missing or extra files.
   The [comparator](../scripts/parity/compare.sh) reads the expected
   path list from Git, not every file on disk.
3. Read `diff` beside `output/`. Python runs Ruff fixes and formatting;
   Rust runs rustfmt. For formatter failures check `format.log`. Java and
   TypeScript files are compared as emitted.

### Review an intentional change

The comparison never writes to `expected/`. Check the
[compatibility baseline](../docs/contributing/rust-parity.md) **before**
copying files. The `v0.12.1` inputs and outputs are historical references,
with specific reviewed differences for Python and TypeScript. Don't replace
them or regenerate their hashes from current output. Prefer a separately
named fixture for new behavior.

For an unpinned fixture, review the output, copy only the intended files
into `expected/` and remove obsolete ones. Include added and removed paths
in the Git index before rerunning the comparison. Then run the relevant
language harness. See [template authoring](../docs/contributing/template-authoring.md)
for renderer and fixture changes.
