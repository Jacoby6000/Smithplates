# TypeScript template golden tests

The Rust CLI generates HTTP clients and models from each projected Smithy
model and the `plugins.smithplates` settings in `smithy-build.json`.
The golden comparison checks the emitted TypeScript without reformatting it.

## Layout

```
templates/typescript/tests/<case-name>/
  smithy/
  smithy-build.json                # plugins.smithplates.typescript.http.client
  expected/
    src/generated/<smithy namespace>/<service>/client/*.ts
    src/generated/<smithy namespace>/<service>/clients/*.ts
    src/generated/<smithy namespace>/*.ts
    src/generated/smithplates/codegen/http/httpProblem.ts   # shared HttpProblem base when @httpProblem is used
```

## Cases

| Case | What it validates |
|------|-------------------|
| `http-fetch-combined-api` | Fetch client + models for a multi-route `@httpService` |
| `http-axios-combined-api` | Axios client variant of the same shape |
| `http-fetch-auth-client-api` | Credential order, bearer and API keys, browser cookies, optional and public operations |
| `http-fetch-websocket-api` | `@websocket` client (`websocketClient.ts`) with fetch REST clients |

## Run from the repository root

```bash
./scripts/run-template-golden-tests.sh 'typescript/*'
./validate --target typescript
```

The first command compares all TypeScript fixtures. The second also runs the
[TypeScript harness](../../../language-test-harnesses/typescript/) on fresh
output. It runs `tsc --noEmit` for fixtures with a `tsconfig.json` and
`tsx --test` for `*.test.ts` files at those fixture roots.

See [how to update goldens](../../README.md#compare-and-update-goldens).
Run `./validate --target examples/typescript` for the [petstore client](../../../example/typescript/).
