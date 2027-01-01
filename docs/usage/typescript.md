# Call an HTTP service from TypeScript

Generate a client for `WidgetApi` and call `GET /health` against a local
Node.js server. Choose **Fetch** for [authenticated REST requests](#authenticate-a-fetch-request).
Both Fetch and axios support the anonymous check below.

Use Node.js 22 or newer and npm. Start in the [HTTP tutorial](../tutorials/http.md)
project root. If you only need TypeScript, follow the [CLI setup](getting-started.md),
skip the Python steps and copy the [WidgetApi model](../tutorials/http.md#author-an-http-model)
to `model/api.smithy`.

## Choose a client and generate it

Save `settings.json` for Node's built-in Fetch. To keep generating Python
too, [put both languages in the same file](configuration.md#http-only).
That example uses separate output directories. Replace `smithplates/src/`
with `smithplates/typescript/src/` in the `ls` command and in both
`paths` and `include` in `tsconfig.json` below.

```json
{
  "typescript": {
    "http": {
      "client": { "httpLibrary": "fetch" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

For axios, change `"fetch"` to `"axios"` before building. Use a fresh
output directory when switching clients to avoid stale modules.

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

## Authenticate a Fetch request

In a copy of the example, add `@httpBearerAuth` just above `service WidgetApi`
in `model/api.smithy`. Keep `@httpService`. Set `typescript.http.client.httpLibrary`
to `"fetch"` and [regenerate](#choose-a-client-and-generate-it). The anonymous
client has no credential argument. With axios, generation fails with
`authenticated REST operation 'HealthCheck' is not supported by HTTP target 'axios'`.

**Local test only:** replace the `const clients` line in `check.mts`:

```typescript
const clients = createApiClients(`http://127.0.0.1:${address.port}`, fetch, {
  resolveAuth(schemeId) {
    return schemeId === "smithy.api#httpBearerAuth"
      ? { schemeId, value: "test-only" }
      : undefined;
  },
});
```

In the server callback, insert this check before `res.writeHead(200, ...)`:

```typescript
assert.equal(req.headers.authorization, "Bearer test-only");
```

[Type-check and run](#send-a-typed-request) again. Expect `GET /health: ok`.
The client adds `Bearer` itself. If the provider returns `undefined` for
this required scheme, the call fails before sending.

In your application, supply a token at runtime and use HTTPS. See
[client credentials](http/authentication.md#supply-credentials-on-clients)
for API keys and browser-managed cookies. TypeScript WebSockets support
anonymous connections only.

## Handle response errors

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

See the [HTTP bindings](http-plugin.md#bind-path-query-headers-and-body) and the
[TypeScript Petstore example](../../example/typescript/) for a larger client.
