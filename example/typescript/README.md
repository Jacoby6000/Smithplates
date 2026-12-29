# TypeScript Petstore client

This project generates a `fetch` client for the [Petstore API](../petstore-smithy-spec/).
It has no server or SQL output.

## Typecheck

With Bash 4+, Node.js 22 and npm, check the committed code from `example/typescript/`:

```bash
../scripts/typescript/run-tests.sh
```

The runner installs missing dependencies, type-checks with the local `tsc`
and runs the [smoke test](tests/smoke.test.ts) with `tsx`. Expect
`loads generated client module` to pass. It imports `PetsApiClient` without
sending requests. For type checking alone, run `../scripts/typescript/run-linters.sh`.
If `generated/*` fails to resolve, check [tsconfig.json](tsconfig.json).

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
