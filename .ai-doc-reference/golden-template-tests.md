# Golden template tests

Run from the repository root. The [wrapper](../scripts/run-template-golden-tests.sh)
accepts one quoted `language/case` glob. Omit it to compare all cases.
See [tool prerequisites](../CONTRIBUTING.md#tools-by-target).

```bash
./scripts/run-template-golden-tests.sh 'python/sql-enums'
./scripts/run-template-golden-tests.sh 'typescript/http-*'
./scripts/run-template-golden-tests.sh
```

## Discovery and projection

1. Add a case under [Python](../templates/python/tests/),
   [TypeScript](../templates/typescript/tests/) or [Rust](../templates/rust/tests/).
   Both scripts discover `tests/<case>/smithy/`. A new language requires
   updating both language lists.
2. Put the Smithy sources in `smithy/`. Alongside it, `smithy-build.json`
   must have `"sources": ["smithy"]` and a `plugins.smithplates` object.
   [Project.java](../scripts/rust-parity/Project.java) extracts that value and
   assembles the fixture with the [trait models](../rust/traits/models/).
   It disables model validation for compatibility. Use the [Java Smithy checks](../docs/contributing/rust-java.md)
   to exercise host validation and `run::` integration.
3. The wrapper builds the CLI and [projects all cases](../scripts/rust-parity/project.sh)
   before filtering comparisons. Inspect `rust/target/fixtures/<language>/<case>/{model,settings}.json`.
   For each [external deck fixture](../rust/generator/templates/external/),
   the script rewrites the matching Python case's settings to enable filesystem
   templates and point `additionalTemplatesDirectory` at that deck.

## Compare and refresh

The [comparator](../scripts/rust-parity/compare.sh) generates each case in a
fresh directory. Under the printed `Report:` path, open `<language>/<case>/`:

- `status`, `stdout`, `stderr`: CLI result. `python/http-additional-templates-path-collision`
  must fail with `Duplicate resolved output path` and leave no files.
- `expected.paths`, `actual.paths`, `diff`: tracked paths under `expected/`
  versus the complete output tree, then content differences. Successful
  fixtures require at least one tracked file. An unmatched glob fails.
- `format.log`, `output/`: Python runs locked Ruff fix and format; Rust runs
  `rustfmt --edition 2024` from its harness. Other files, including TypeScript
  and migration SQL, compare as generated.

For an intentional change, review `output/`, copy the affected files into
`expected/`, remove obsolete paths and stage new paths before rerunning.
For a new case, the first comparison can fail while still producing `output/`;
check `status` and `format.log` before using it. Keep hand-written tests
outside `expected/`. Include shared helpers, migrations, SQL enum files and
the root `testOutputDir/conftest.py` when generated. See the
[fixture workflow](../docs/contributing/template-authoring.md#adding-or-updating-a-golden-case).

## Execute generated code

[`scripts/run-tests.sh`](../scripts/run-tests.sh) passes complete comparison
reports to the [isolated harness runner](../scripts/rust-parity/run-harnesses.sh).
Use `./validate --target templates` for all suites, or select `python`,
`typescript` or `rust`. Python includes a separate OpenTelemetry build.
The harness directory's `logs/` contains lint and execution results.

`python/db`, `python/db/sqlite` and `python/db/postgres` compare all Python
SQL fixtures, then run the filtered Python harness on checked-in output.
For derived tests, include insert and select-one operations and check CRUD,
commit and rollback. See [database integration tests](../docs/contributing/integration-tests.md)
and [example tests](../docs/contributing/testing.md#example-tests).
