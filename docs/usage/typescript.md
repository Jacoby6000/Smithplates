# Call an HTTP service from TypeScript

Generate a Fetch or axios client for `WidgetApi` and call `GET /health`.
The check starts a local Node.js server on a free port and closes it after
one request. You don't need a running application server or a Rust toolchain.

Use Node.js 22 or newer and npm. Start in the [HTTP tutorial](../tutorials/http.md)
project root. If you only need TypeScript, follow the [CLI setup](getting-started.md),
skip the Python steps and copy the [WidgetApi model](../tutorials/http.md#author-an-http-model)
to `model/api.smithy`.

## Choose a client and generate it

Use this `settings.json` for Node's built-in Fetch. To keep generating
Python too, add the `typescript` key alongside `python` instead of
replacing the file.

```json
{
  "typescript": {
    "http": {
      "rootNamespace": "generated",
      "client": { "httpLibrary": "fetch" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

For axios, change `"fetch"` to `"axios"` before building. Choose Fetch if
your service uses modeled authentication.

```sh
smithy build --projection source --plugin smithplates
ls build/smithy/source/smithplates/src/generated/example/api/widgetApi/client/
```

Look for `clientRegistry.ts`, `clientResponse.ts` and `operationBindings.ts`,
even if Smithy reports zero artifacts. The `system` tag puts `healthCheck()`
in `widgetApi/clients/systemClient.ts`. The result type lives in
`example/api/healthCheckOutput.ts`.

## Resolve generated imports

Skip `npm init` if you already have a `package.json`.

```sh
npm init -y
npm install -D typescript@5.9.3 tsx@4.23.16 @types/node@22
```

For axios only, also run `npm install axios@1.23.0`.

Save `tsconfig.json` beside `smithy-build.json`. Map the `rootNamespace`
prefix to the actual `sourceOutputDir` under Smithy's plugin output.

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "types": ["node"],
    "paths": {
      "generated/*": ["./build/smithy/source/smithplates/src/generated/*"]
    }
  },
  "include": ["check.mts", "build/smithy/source/smithplates/src/generated/**/*.ts"]
}
```

`paths` lets TypeScript find the files but doesn't rewrite imports in
emitted JavaScript. `tsx` reads the same mapping at runtime. If your app
uses a bundler instead, configure its `generated` alias too.

## Send a typed request

Save `check.mts` in the project root, outside the generated tree:

```typescript
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import type { HealthCheckOutput } from "generated/example/api/healthCheckOutput";
import { createApiClients } from "generated/example/api/widgetApi/client/clientRegistry";

const server = createServer((req, res) => {
  if (req.method !== "GET" || req.url !== "/health") {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { "Content-Type": "application/json" });
  res.end('{"status":"ok"}');
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
try {
  const address = server.address();
  assert(address && typeof address === "object");
  const clients = createApiClients(`http://127.0.0.1:${address.port}`);
  const result: HealthCheckOutput = await clients.systemClient.healthCheck();
  assert.equal(result.status, "ok");
  console.log("GET /health:", result.status);
} finally {
  server.close();
}
```

Type-check the project, then run it:

```sh
npx tsc --noEmit
NO_PROXY=127.0.0.1 node --import tsx check.mts
```

Expect no type errors and `GET /health: ok`. If `generated/...` doesn't
resolve, check the build path and run both commands from the directory
containing `tsconfig.json`.

## Handle errors and authentication

In your app, pass the service base URL to `createApiClients`. Catch
request failures around `await` and check the returned data: `status` is
optional and nullable, and the generated type doesn't validate the JSON.

To test a failure, change `200` to `503` in `check.mts` and rerun it.
`HealthCheck` only declares `200`. Fetch passes the response to the
generated parser, which throws `No HTTP binding registered for response
status 503`. By default, axios rejects with an `AxiosError` before parsing.
Restore `200` after the check.

For operations with modeled error bodies, the parser can **return** an
error model. To let it handle those statuses with axios, pass an instance
with a matching `validateStatus` as the second argument to `createApiClients`.

Use Fetch for [modeled authentication](http/authentication.md). For bearer
tokens or API keys, an authenticated client accepts
`createApiClients(baseUrl, fetch, provider)`. Cookie auth relies on the
browser. Authenticated axios operations and authenticated TypeScript
WebSockets aren't supported.

See the [HTTP plugin](http-plugin.md) for wire bindings and the
[TypeScript Petstore example](../../example/typescript/) for a larger client.
