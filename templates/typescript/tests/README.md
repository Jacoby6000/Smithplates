# TypeScript HTTP client fixtures

Compare emitted TypeScript or run the clients against controlled transports.
These tests don't need the Petstore server. For live requests, use the
[Petstore cross-implementation tests](../../../example/typescript/README.md#cross-implementation-tests).

## Run from the repository root

Use the [golden comparison tools](../../README.md#compare-and-update-goldens).
The first command checks paths and bytes without formatting. The second
also needs Node.js 22 and npm to type-check and execute fresh output.

```bash
./scripts/run-template-golden-tests.sh 'typescript/*'
./validate --target typescript
```

Expect four passing comparisons. For the full run, also look for
`PASS typescript run-linters` and `PASS typescript run-tests`. For generated
changes, read `typescript/<fixture>/diff` in the printed `Report:` directory.
For compiler or test failures, read `logs/typescript-*.log` in the `Harness:`
directory. See [how to inspect a run](../../../language-test-harnesses/README.md#inspect-a-run).

## Cases

| Test | Behavior under test |
| --- | --- |
| [Fetch](http-fetch-combined-api/http.test.ts) | Browser receiver, injected fetch, encoded labels, repeated queries, JSON payloads and modeled errors |
| [Axios](http-axios-combined-api/http.test.ts) | Encoded labels, idempotency header and nested JSON payload |
| [Authentication](http-fetch-auth-client-api/auth-client.test.ts) | Credential order, API keys, bearer tokens, browser cookies, optional and public operations |
| [WebSockets](http-fetch-websocket-api/connection.test.ts) | Simulated text and binary frames, path labels, receive-only watches and unsubscribe |

## Layout

Each directory pairs `smithy/` with `smithy-build.json`. Check
`plugins.smithplates.typescript.http.client` for the transport. Under
`expected/src/generated/`, namespace models sit beside the service directory:
`client/` contains bindings, parsing and registration; `clients/` contains
route clients. Look under `smithplates/codegen/http/` for the shared
`httpProblem.ts` base.

Keep hand-written `tsconfig.json` and `*.test.ts` at the fixture root,
outside `expected/`. The [harness](../../../language-test-harnesses/typescript/)
runs `tsc --noEmit` for each config and `tsx --test` for its root tests.
A missing config skips both checks, even when generation passes.

The [historical baseline](../../../docs/contributing/rust-parity.md) preserves
the original Scala fetch clients separately. The current comparison requires
the reviewed `fetchFn.bind(globalThis)` correction. Don't replace those
references with fresh output.
