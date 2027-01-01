# Switch from checked-in files to build-time generation

Before changing your build, verify that it can reproduce the files your
application imports. Keep the model, settings and application code fixed
for this comparison. To test a model change instead, [compare two projections](regeneration.md).

## Compare the source trees

Start with a working project that checks in `src/generated/`. This example
uses [Java Smithy with `run::smithplates`](getting-started.md#connect-java-smithy-to-the-cli)
and `sourceOutputDir: "src/generated"`. Pin the [generator and traits](rust-install.md)
to the same build on developer machines and in CI.

From the project root, choose an unused `candidate/` directory. The CLI
doesn't remove obsolete files. Stop if generation fails.

```sh
smithy build --projection source --plugin smithplates --output candidate
diff -ru src/generated candidate/source/smithplates/src/generated
```

No output from `diff` and exit status 0 mean the trees match. Exit status
1 means they differ. Check missing files, service filters, formatter
settings and [package paths](configuration.md#namespace-aware-layout).
Move any hand-written logic out of generated files before switching.

**Keep applied SQL migrations separate.** A regenerated schema describes
an empty database. Preserve the deployed snapshot and history; review
[forward SQL](sql/migrations.md#forward-migrations) independently.

## Test without the checked-in package

Run application tests in a clean checkout with the checked-in package
excluded from imports. For the [HTTP example](../tutorials/http.md),
use the project's virtual environment:

```sh
PYTHONPATH=candidate/source/smithplates/src python -c 'import generated; print(list(generated.__path__))'
PYTHONPATH=candidate/source/smithplates/src python check_http.py
```

Expect only the candidate's `src/generated` path and `GET /health: 200 ok`.
If another package appears, check [stale imports](troubleshooting.md#the-application-runs-old-code-or-cannot-import-a-module).

Run generation before compiling, testing or packaging the application.
Include the complete generated source tree and any [generated test fixtures](sql/repositories.md#run-the-generated-tests).
Remove the checked-in copy only after a clean build passes without it.
