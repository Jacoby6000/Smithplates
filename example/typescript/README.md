# TypeScript petstore client

Client-only Smithplates reference against the shared [`petstore-smithy-spec`](../petstore-smithy-spec/) model.

## What it generates

- TypeScript HTTP client (`httpLibrary: "fetch"` in [`smithy-build.json.template`](smithy-build.json.template))
- Shared API models and `smithplates/codegen/http/httpProblem.ts`
- WebSocket client module when the service declares `@websocket` operations

There is no SQL or HTTP server output in this example.

## Regenerate

From the repository root with the [example tools](../../CONTRIBUTING.md#tools-by-target):

```bash
./scripts/run-example-build.sh typescript
```

Or run `./build-generated.sh` from `example/typescript/`. The script renders
`smithy-build.json` and `build/smithy/settings.json` from the template.
Java Smithy invokes the Rust CLI through `run::smithplates`, then the script
replaces `src/generated/` with the output. It reuses the local binary if
present. [Rebuild it](../petstore-smithy-spec/README.md#regenerate-the-petstore-examples)
after changing the generator or bundled templates.

## Typecheck

Run `./validate --target examples/typescript` from the repository root to
rebuild, regenerate, type-check and run the client tests. To check the
existing output from `example/typescript/`:

```bash
npm install
npm run typecheck
```

## Cross-implementation tests

From `example/typescript/`, use `uv` and the [Python server](../python/)
to run the shared cases:

```bash
../tests/run-tests.sh typescript python
```

See [`../tests/README.md`](../tests/README.md) for the shared HTTP case harness.
