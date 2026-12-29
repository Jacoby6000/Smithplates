# TypeScript Petstore client

This project generates a `fetch` client for the [Petstore API](../petstore-smithy-spec/).
It has no server or SQL output.

## Typecheck

Check the committed code with Node.js 22 and npm from `example/typescript/`:

```bash
npm install
npm run typecheck
npx tsx --test tests/*.test.ts
```

Expect no TypeScript diagnostics and a passing `loads generated client module`
test. The [smoke test](tests/smoke.test.ts) imports `PetsApiClient`; it
doesn't send requests. If `generated/*` fails to resolve, check the path
mapping in [tsconfig.json](tsconfig.json) and run `tsc` through the project
script rather than passing individual files.

## What it generates

Under `src/generated/`, look in `petstore/api/` for models and in
`petstore/api/petstore/` for service-specific code:

- `client/` holds the registry, operation bindings and response parser.
- `clients/` holds route clients and `websocketClient.ts` for `PetEvents`.

The shared `HttpProblem` base lives separately at
`src/generated/smithplates/codegen/http/httpProblem.ts`.

## Cross-implementation tests

With Python 3.12, `uv` and the [Python example](../python/) present, run
from `example/typescript/` after `npm install`:

```bash
../tests/run-tests.sh typescript python
```

The runner starts FastAPI and uses fetch with the generated bindings and
parser. Expect ten passes and zero failures. To isolate a failure, append
the [case name](../tests/README.md#cases), such as `http-response-bindings`.

## Regenerate

Edit [smithy-build.json.template](smithy-build.json.template), not the
rendered configuration or generated files. With the [build tools](../README.md#build-tools),
run `./build-generated.sh` from `example/typescript/`. It replaces
`src/generated/` and, if emitted, `tests/generated/`. Rerun the checks above.

From the **repository root**, `./validate --target examples/typescript`
builds the local generator, regenerates, type-checks and runs the smoke
test. It doesn't run the shared server cases. For Axios, authentication
or WebSocket behavior, see the [TypeScript fixtures](../../templates/typescript/tests/).
