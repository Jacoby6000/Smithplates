# HTTP plugin

For optional FastAPI, HTTPX/HTTPX2 and WebSocket tracing and metrics, see
[Python OpenTelemetry](python-opentelemetry.md).

For bundled Rust async reqwest clients, see [Rust configuration, usage and
limitations](rust-http-client.md). Rust has no bundled server or WebSocket target.

Smithplates HTTP codegen turns Smithy `@httpService` models into:

- **Python/FastAPI** server wiring (route groups, protocols, app factory, WebSockets);
- **Python/HTTPX or HTTPX2** and **TypeScript** (axios or fetch) HTTP clients from the same model;
- shared API models and RFC 9457 problem-detail helpers.

## Trait cheat sheet

| Trait / shape | Apply to | Purpose |
|---------------|----------|---------|
| `@httpService` | service | Select the service for Smithplates HTTP codegen |
| `@http` | operation | Method, URI, and success status (also required on `@websocket` ops for the path) |
| `@tags` | operation | Route-group / client module grouping |
| `@httpProblem` | error structure | RFC 9457 problem details (+ optional implied `@httpError`) |
| `@httpStaticHeader` | output structure | Fixed response header binding |
| `@websocket` | operation | Bidirectional WebSocket endpoint (skipped by REST generation) |
| `@nestedProperties` | `@httpPayload` member | Flatten the payload target as the wire body |
| Smithy `@auth` / `@optionalAuth` | service / operation | Select ordered authentication alternatives and optional authentication |
| Smithy `@httpBearerAuth` / `@httpApiKeyAuth` | service | Configure bearer or header/query API-key authentication |
| `@httpCookieAuth` | service | Configure a named browser or HTTP-client cookie authentication scheme |
| `@signedBy("memberName")` | required `@httpPayload` input member | Verify the original bytes before decoding a Python request |
| Smithy `@httpLabel` / `@httpQuery` / `@httpHeader` / `@httpPayload` | members | Standard HTTP binding traits |

Full trait tables: [`modules/smithplates-plugin/README.md`](../../modules/smithplates-plugin/README.md).

## Modeling

Use Smithy HTTP traits for the wire contract and Smithplates HTTP traits for codegen-specific behavior:

- `@httpService` marks the service for Smithplates HTTP codegen.
- Smithy `@http` declares method, URI, and response code.
- Smithy `@tags` group operations into generated route modules.
- `@httpProblem` generates RFC 9457-style problem detail exceptions and response helpers.
- `@httpStaticHeader` adds fixed response headers for generated response bindings.
- Smithy `@nestedProperties` on a single `@httpPayload` member flattens that member's target structure as the HTTP request body while the operation input shape is reconstructed for dispatch (see [Nested payload bodies](#nested-payload-bodies)).
- `@websocket` promotes an operation into a bidirectional WebSocket endpoint (see [WebSockets](#websockets)).

Keep HTTP shapes in a namespace dedicated to the API contract. Do not reuse SQL table shapes as HTTP request or response shapes; map between generated API and database models in hand-written application code.

### Python request validation

FastAPI validates HTTP bodies, path labels, query parameters, headers and WebSocket
messages before dispatch. Shared Python models and clients skip request constraints
on responses. Declare bounds on a member or its target:

```smithy
@range(min: 1, max: 100)
integer Quantity

structure Order {
    @required @length(min: 1, max: 32)
    sku: String
    quantity: Quantity = 1
    expedited: Boolean = false
}
```

Omitting `quantity` supplies `1`. FastAPI rejects requests with explicit `null`, `0` or `101`.
`@range` bounds are inclusive. `@length` constrains strings, blobs, lists and maps.
Either bound may be omitted. Member bounds take precedence over the same trait on the target.

`@pattern` uses Python `re` for lookarounds. `@uniqueItems` rejects duplicates
without reordering lists. Validation recurses through structures, unions, list
elements, map keys and values. Sparse HTTP and WebSocket lists preserve `null`
elements; repeated query parameters require non-null elements.

Defaults under `python.http.server.validation`:

```json
{"strict": true, "extra_fields": "ignore"}
```

- `strict` checks JSON primitive and `intEnum` types. An integer accepts `2` but rejects `"2"`.
  Set it to `false` to permit coercion. Path, query and header values still decode from text.
- `extra_fields` drops unknown fields by default. Use `"allow"` to retain them or `"forbid"` to reject them.

**Omission and null.** Omitted members receive scalar, enum or empty collection
defaults, even on `@required` members and WebSocket messages. Collections are fresh
per instance or frame. Path labels remain mandatory. A whole document may be omitted
if every member is optional or defaulted. Explicit `null` on a defaulted body returns
422 through `handle_validation_error`. Optional `@nestedProperties` payloads accept
both omission and `null` as `None`.

**Wire format.** With path, header or query bindings, multiple body members form
one JSON object; a single member stays unwrapped. String payloads accept UTF-8
`text/plain` or JSON strings. Pass `None` in a generated client to omit a defaulted
body argument. Generated transports use Smithy wire names and keep response headers
out of JSON. When dumping models directly, use `model_dump(mode="json", by_alias=True)`.

When packaging combined server and client output, include
`smithplates/codegen/http/request_validation.py` with the models.
Only the server needs `body_validation.py` and FastAPI.

### Python binding options

- [Model validation and nullable keys](python-model-policies.md)
- [Partial route groups and native responses](python-fastapi-routing.md)
- [Root JSON, multipart files, request presence and alternate 204 responses](python-client-bindings.md)

### Signed request payloads

The bundled Python FastAPI server and HTTPX/HTTPX2 clients support
`smithplates.codegen.http#signedBy`. Reference the **Smithy member name**,
not the HTTP wire name. Bind that required string member with `@httpHeader`,
`@httpQuery` or `@httpLabel`. The signature must be available before reading
the payload.

Signed operations and operations with blob inputs or outputs reject query
literals in `@http(uri: ...)`. Use `@httpQuery` members instead. Signed and
raw blob inputs reserve `Content-Type`, `Content-Length` and `Transfer-Encoding`
for the transport. Neither input members nor active auth schemes can bind
these headers, even for optional blobs.

```smithy
use smithplates.codegen.http#signedBy

structure Notification {
    @required message: String
}

structure ReceiveInput {
    @required @httpHeader("X-Signature") proof: String
    @required @httpPayload @signedBy("proof") body: Notification
}
```

Bundled Python REST targets reject flattened input members that map to the
same parameter, such as `proofValue` and `proof_value`. Rename one member
and update any `@signedBy` reference to it. The wire header can stay the same.
Modeled `request` and `services` parameters keep their handler keywords.
FastAPI renames its injected arguments when needed.

Pass `signature_verifier=` to `configure_services` or `create_app`. Implement
`async def verify(self, signature: str, payload: bytes) -> bool`. Ordinary
authentication runs first. Missing, blank, duplicate or rejected signatures
and missing verifiers return 401. After verification, the server validates
the JSON and calls the handler with `proof` and a typed `Notification`.
Signed `BigDecimal` values, including nested fields, retain decimal precision
through range validation and dispatch. Numbers in `Document` values and
retained extra fields (`extra_fields: "allow"`) remain Python `int` or finite
`float` values and serialize as JSON numbers when forwarded.
Signed strings accept UTF-8 `text/plain` (quotes are literal) or an
`application/json` string. Generated clients send JSON. For a defaulted
JSON payload (including strings and enums), `None` signs and sends zero bytes. FastAPI verifies those bytes
before validating the default. Generation rejects non-null signed defaults
that the generator cannot render, including timestamp, document and blob defaults.
`@default(null)` clears a target default; the signed body remains required.
Top-level JSON `null` returns 422, even for `Document` and named document shapes.
The OpenAPI request schema excludes only the root null. Nested document
values can be null. Signed clients preserve explicit nulls in model fields and
retained extras. An extra matching a Python field name does not supply its
wire alias. Clients omit untouched defaults and send explicitly supplied
defaults, including empty collections. Populating a default list or map in
place also sends it. An empty `text/plain` body is an empty string. Invalid UTF-8,
malformed JSON (including bare `NaN`, `Infinity` and `-Infinity` at any depth),
unpaired Unicode surrogates in JSON strings or keys (including overwritten values),
floating-point overflow in `Float`, `Double` or `Document`, and constraint
violations return 422. Finite `BigDecimal` values retain their precision
even outside the float range. Applications own the algorithm, keys and
replay policy. Only the body bytes are signed.

Pass `signature_signer=` to a client registry factory or a route-group client
with signed operations. The registry forwards it only to those groups.
Implement `def sign(self, payload: bytes) -> str`. The client signs the same
bytes it sends. Non-finite JSON numbers and unpaired Unicode surrogates raise
`ValueError` before signing or sending, including in map keys, nested models
and extras. Without a signer, supply
the signature member explicitly. An injected signer takes precedence.
Signed requests require a non-streaming
payload. Template overrides and unsupported targets fail generation.
Clients with OpenTelemetry tracing reserve `traceparent` and `tracestate`
for propagation. Signed and binary operations reject these request headers
for signatures, other input members and active API keys. Query parameters
and metrics-only clients are unaffected.

For a single `@httpLabel` segment, use a URL-safe proof alphabet such as
Base64url. Only greedy labels (`{proof+}`) allow `/` because ASGI decodes
`%2F` before routing. Clients reject `.` and `..` as whole path segments
in any label, including upload keys. Pass the original proof without percent-encoding.
For signed requests and binary transfers, explicit query values override
same-name client defaults and preserve other query parameters.
An empty list clears that key; `None` inherits the client default.
Unmodeled HTTP errors raise the client's `HTTPStatusError` with the response
attached. For streaming downloads, the exception retains the first 1 MiB of
the decoded error body. Modeled errors still decode to their generated types.

### Binary and streaming payloads

Use `@httpPayload` on a blob for raw bytes. `@mediaType` sets the content type
and defaults to `application/octet-stream`. A blob with `@mediaType("application/json")`
still passes through as bytes, including whitespace. Add `@signedBy` to an
input blob to verify it without parsing. FastAPI limits buffered blob and
signed requests to 1 MiB by default. Set `max_body_bytes=` on `create_app` or
`configure_services` to change it. Oversized requests return 413.
FastAPI documents the body and required signature parameter in OpenAPI.
Use `@httpStaticHeader` on the output structure to set a fixed response
header, including a `Content-Type` override.

For optional blob inputs, pass `None` to omit the body and its `Content-Type`,
even when the HTTP client has a default content type.
FastAPI dispatches an empty untyped body as `None`. An explicit empty blob
includes `Content-Type` and must satisfy `@length` like any other blob.
When a payload or proof is named `auth`, the handler receives the authentication
context as `auth_` (with additional underscores if needed). A parameter named
`self` becomes `self_` in client and handler methods.

```smithy
@streaming
@mediaType("application/zip")
blob Archive

structure UploadInput {
    @required @httpPayload archive: Archive
}

structure DownloadOutput {
    @required @httpPayload archive: Archive
}
```

FastAPI handlers consume and return async iterables of bytes. A streaming
request is read as the handler iterates. Mark streaming members `@required`
or use `@default("")` for an omissible stream. The handler receives `None`
for omission and an iterable for an explicitly typed empty stream. Optional
streams without `Content-Type` read one chunk to detect omission. Use `@length` for byte limits:
the maximum is checked before each chunk is yielded and the minimum at EOF.
The buffered request limit does not apply to streams.

Async clients accept async iterables for uploads. Consume downloads inside
the context manager so early exit closes the response:

```python
await client.upload(archive=source)
async with client.download() as chunks:
    async for chunk in chunks:
        await sink.write(chunk)
```

Use `with` and normal iterables for sync clients. For operations with modeled
errors, check the returned error type before iterating. The bundled Python
targets support blob responses with static headers, not dynamic response
header members. The bundled TypeScript and Rust clients reject blob payloads.

### Authentication

Smithplates implements Smithy 2.0 authentication alternatives for generated
FastAPI servers, Python HTTPX/HTTPX2 REST clients, and TypeScript fetch clients.
Apply authentication definitions to the service, use `@auth` to select their
priority, override the selection on individual operations, and use
`@optionalAuth` when an operation supports both identified and anonymous calls:

```smithy
use smithplates.codegen.http#httpCookieAuth
use smithy.api#auth
use smithy.api#httpBearerAuth
use smithy.api#optionalAuth

@httpBearerAuth
@httpCookieAuth(name: "__Host-session")
@auth([httpBearerAuth, httpCookieAuth])
service DashboardApi {
    version: "1"
    operations: [Profile, PublicStats]
}

@optionalAuth
operation Profile { /* ... */ }

@auth([])
operation PublicStats { /* ... */ }
```

Supported schemes are Smithy `@httpBearerAuth`, Smithy `@httpApiKeyAuth`, and
Smithplates `@httpCookieAuth`. Header names are matched case-insensitively;
query names are case-sensitive. Codegen rejects unsupported auth schemes,
unconfigured operation references, invalid API-key combinations, and conflicts
between authentication locations and modeled HTTP input bindings.

Generated FastAPI applications require an `AuthVerifier` when their service
configures authentication. The verifier receives an `AuthCredential` and
returns an application-owned identity or `None`. Protected protocol methods
receive `AuthContext`; optional-auth methods receive `AuthContext | None`.
Missing or invalid required credentials are rejected before service dispatch,
and malformed credentials do not silently become anonymous on optional-auth
operations.

Python client registries accept an optional `AuthProvider` that resolves a
credential for each modeled scheme in priority order. Required operations fail
before network I/O when no usable credential exists. TypeScript fetch clients
use the same provider contract for bearer and API-key auth. Cookie auth remains
compatible with `HttpOnly`: fetch clients never read or synthesize the cookie
and instead set `credentials: "include"`; Python clients can provide a cookie
credential explicitly.

Python [WebSockets](#websockets) support bearer authentication. Other WebSocket
auth schemes, authenticated TypeScript WebSockets, authenticated axios clients, and custom
template roots without an explicit Smithplates auth implementation are not yet
supported. Smithplates rejects those combinations rather than generating an
unauthenticated transport. Consumer templates that override bundled artifacts
are also rejected for authenticated services. Mark a WebSocket operation with
`@auth([])` only when it is intentionally public.

### Route groups

Smithy `@tags` drive generated route modules. For example, operations tagged with `system` render into a system route module:

```smithy
@tags(["system"])
@http(method: "GET", uri: "/health", code: 200)
operation HealthCheck {
    output: HealthCheckOutput
}
```

Group operations around API ownership, not persistence tables. A route group usually maps to a service implementation class in hand-written application code.

## Configuration

HTTP settings live under `smithplates.<language>.http`. Configure `server`, `client`, or both. Every target must declare at least one `outputs` entry specifying where generated code is written:

```json
{
  "plugins": {
    "smithplates": {
      "python": {
        "http": {
          "rootNamespace": "generated",
          "server": {
            "webFramework": "fastapi"
          },
          "client": {
            "httpLibrary": "httpx",
            "mode": "both"
          },
          "outputs": [
            { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
          ]
        }
      },
      "typescript": {
        "http": {
          "rootNamespace": "generated",
          "client": {
            "httpLibrary": "fetch"
          },
          "outputs": [
            { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
          ]
        }
      }
    }
  }
}
```

Bundled targets today:

| Language | Server | Client libraries |
|----------|--------|------------------|
| `python` | FastAPI (`webFramework: "fastapi"`) | `httpx` (default) or `httpx2` |
| `typescript` | — (client-only) | `fetch` or `axios` |

Non-bundled languages or frameworks require an explicit `templateDirectory` with an `outputs.json` deck.

Python HTTPX and HTTPX2 REST clients support `mode: "async"`, `"sync"`, or `"both"`. HTTPX is the default client library and async is the default mode, preserving the original generated API. WebSocket clients remain asynchronous in every mode.

Optional `rootNamespace` (default `generated` for bundled Python) prefixes Python import packages. Filesystem layout is `<sourceOutputDir>/<smithy namespace path>/` (for example `example` for a service in namespace `example`). When both `server` and `client` are enabled, the server pass emits models once; the client pass reuses them.

### Output entries

The `outputs` array is required. Omit `services` to select all HTTP services, or list specific services:

```json
{
  "http": {
    "server": { "webFramework": "fastapi" },
    "outputs": [
      {
        "services": ["ServerApi"],
        "sourceOutputDir": "src/generated/server",
        "testOutputDir": "server/tests",
        "packageName": "generated.server"
      },
      {
        "services": ["RunnerApi"],
        "sourceOutputDir": "src/generated/runner",
        "testOutputDir": "runner/tests",
        "packageName": "generated.runner"
      }
    ]
  }
}
```

Each entry in `outputs` supports:

| Field | Required | Description |
|-------|----------|-------------|
| `sourceOutputDir` | Yes | Directory for generated source artifacts. |
| `testOutputDir` | Unless `targets` is set | Directory for generated test artifacts. Defaults to `tests` with explicit `targets`. |
| `targets` | No | Select `client`, `server`, `models`, `runtime`, or a combination. Omit for the full configured output. |
| `tags` | No | Include operations whose route group (first `@tags` value) matches any listed tag. |
| `namespaces` | No | For `targets: ["models"]`, emit only exact Smithy namespaces. |
| `services` | No | List of `@httpService` shape IDs to include. Accepts either the full shape ID (`com.example#MyService`) or just the shape name (`MyService`). An empty list is treated as omitted. |
| `packageName` | No | Overrides `server.packageName` / `client.packageName` for this entry's output. |

### Split HTTP output

For separate Python distributions, give each target its own source root. This example assumes the service and all its models live in `example.catalog`.

```json
{
  "python": {
    "http": {
      "rootNamespace": "",
      "namespacePackages": true,
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx" },
      "outputs": [
        { "services": ["Catalog"], "targets": ["client"], "sourceOutputDir": "catalog-client" },
        { "services": ["Catalog"], "targets": ["server"], "sourceOutputDir": "catalog-server" },
        { "namespaces": ["example.catalog"], "targets": ["models"], "sourceOutputDir": "catalog-models" },
        { "targets": ["runtime"], "sourceOutputDir": "shared-runtime" }
      ]
    }
  }
}
```

Put the client or server root, the models root and the runtime root on the Python import path. Destinations do not change imports. `namespacePackages` omits the namespace `__init__.py` but preserves the `client/` and `apis/` initializers. The models root includes service-level `model_validation.py`. Runtime includes shared bindings, auth and validation helpers, the problem base and enabled telemetry helpers.

`targets` selects files, not dependencies. Configure the corresponding `client` or `server` before selecting it. Use lowercase keys for `targets`, `namespaces` and `tags`. Omit a selector or supply a nonempty array; `null` is invalid. Without `namespaces`, model output includes referenced shapes across namespaces. With it, generate each required namespace, including the service namespace for service-scoped helpers. Namespace filtering applies to reachable HTTP shapes, not unrelated shapes in the Smithy model.

In an additional deck, put service-bound model helpers under `models/` relative to `additionalTemplatesDirectory`. Overrides inherit the original output’s target through the entire chain.

For a write-only server, use `{ "services": ["Catalog"], "tags": ["write"], "targets": ["server"], "sourceOutputDir": "writer" }`. The generated factory, service protocol and operation bindings see only matching operations. No match emits no files. Different subsets of the same service still use the same import names; install them in separate environments.

## Generated server output

Generated paths are relative to `build/smithy/source/smithplates/`. For bundled FastAPI templates, Smithplates emits files such as:

```text
<sourceOutputDir>/<smithy namespace>/app_factory.py
<sourceOutputDir>/<smithy namespace>/app_services.py
<sourceOutputDir>/<smithy namespace>/api_response.py
<sourceOutputDir>/<smithy namespace>/<service>/operation_bindings.py
<sourceOutputDir>/<smithy namespace>/apis/<route_group>_api.py
<sourceOutputDir>/<smithy namespace>/apis/<route_group>_api_base.py
<sourceOutputDir>/<smithy namespace>/websocket_routes.py
<sourceOutputDir>/<smithy namespace>/<model_shape>.py
<sourceOutputDir>/smithplates/codegen/http/http_problem.py
<sourceOutputDir>/smithplates/codegen/http/bindings.py
<sourceOutputDir>/smithplates/codegen/http/server_auth.py
```

`websocket_routes.py` is emitted only when the service declares `@websocket` operations. The shared `HttpProblem` base is emitted when `@httpProblem` is used (see [Problem details](#problem-details)).

Generated route modules depend on generated protocol base classes. Application code implements those protocols and passes implementations into the generated app factory or service registry.

## Generated client output

### Python / HTTPX or HTTPX2

Both bundled Python HTTP libraries use one `client/` package per service:

```text
<sourceOutputDir>/<smithy namespace>/<service>/client/__init__.py
<sourceOutputDir>/<smithy namespace>/<service>/client/client_registry.py
<sourceOutputDir>/<smithy namespace>/<service>/client/sync_client_registry.py
<sourceOutputDir>/<smithy namespace>/<service>/client/client_response.py
<sourceOutputDir>/<smithy namespace>/<service>/client/operation_bindings.py
<sourceOutputDir>/smithplates/codegen/http/client_auth.py
<sourceOutputDir>/<smithy namespace>/<service>/client/<route_group>_client.py
<sourceOutputDir>/<smithy namespace>/<service>/client/<route_group>_sync_client.py
<sourceOutputDir>/<smithy namespace>/<service>/client/websocket_client.py
<sourceOutputDir>/<smithy namespace>/<model_shape>.py
```

When upgrading from 0.10.0 or earlier, regenerate into a clean directory and change direct imports such as `from example.store.clients import orders_client` to `from example.store.client import orders_client`. Registry imports stay the same.

Package `smithplates/codegen/http/bindings.py` with the generated models and include the corresponding `client_auth.py` or `server_auth.py` with each target. Regenerate models and targets together. Equivalent operations share read-only binding values; both Python and Smithy names remain valid lookup keys.

The async files are emitted for `mode: "async"` or `"both"`; the `_sync_` files are emitted for `mode: "sync"` or `"both"`. Generated client modules serialize request inputs from Smithy HTTP bindings, issue requests through the selected library, and deserialize responses into the shared models at the namespace root.

**REST client wiring (Python):**

1. Create an `httpx.AsyncClient` or `httpx2.AsyncClient` matching `httpLibrary`.
2. Call `create_api_clients(client, base_url=...)` from the generated client registry.
3. Invoke generated route-group client methods such as `clients.warehouse_api.create_shelf_item(...)`.

For authenticated services, also implement the generated `AuthProvider` and
pass it as `auth_provider=...` to `create_api_clients` or
`create_sync_api_clients`.

For synchronous wiring, create the matching `httpx.Client` or `httpx2.Client`, call `create_sync_api_clients(client, base_url=...)`, and invoke the same route-group methods without `await`. HTTPX and HTTPX2 types are distinct; do not mix clients, responses, transports, or exceptions between them.

### TypeScript / fetch or axios

For bundled TypeScript clients (`httpLibrary: "fetch"` or `"axios"`), Smithplates emits camelCase `.ts` modules such as:

```text
<sourceOutputDir>/<smithy namespace>/client/clientRegistry.ts
<sourceOutputDir>/<smithy namespace>/client/clientResponse.ts
<sourceOutputDir>/<smithy namespace>/client/operationBindings.ts
<sourceOutputDir>/<smithy namespace>/clients/<routeGroup>Client.ts
<sourceOutputDir>/<smithy namespace>/clients/websocketClient.ts
<sourceOutputDir>/<smithy namespace>/<modelShape>.ts
<sourceOutputDir>/smithplates/codegen/http/httpProblem.ts
```

`websocketClient.ts` and `httpProblem.ts` appear when the model uses `@websocket` / `@httpProblem` respectively (see [WebSockets](#websockets)).

**REST client wiring (TypeScript):** construct the generated client registry with your `baseUrl` (and axios instance when using axios), then call the typed route-group client methods. Authenticated fetch services accept a generated `AuthProvider` as the final `createApiClients` argument.

**Smithy `Long` (TypeScript REST):** Both clients expose `Long` as `number` and
accept integers from −9,007,199,254,740,991 to 9,007,199,254,740,991. Generated
methods reject with `RangeError` for unsafe modeled values before sending a request
or returning a decoded response. Checks include nested structures, union
variants, lists, maps, and HTTP labels, query parameters, and headers. Response
JSON checks use Smithy wire names, including `@jsonName`.

The clients use standard JavaScript JSON decoding. There is no full-range
64-bit `Long` mode. If you control the API and need exact values outside the
safe range, model them as decimal `String` values on the wire. The checks do not
cover unmodeled `Document` contents, WebSocket frames, or direct calls to
generated model parsers. With axios, they apply to responses passed to the
generated parser; axios errors rejected by `validateStatus` and custom
transformations are governed by the caller's axios configuration.

See [`example/typescript/`](../../example/typescript/) for a petstore fetch-client reference.

## Nested payload bodies

When an operation input has a single `@httpPayload` member annotated with Smithy `@nestedProperties`, Smithplates treats the **payload target** as the flattened HTTP request body (OpenAPI-style nested properties) and reconstructs the outer input shape when invoking the service protocol. Path/query/header members may still appear alongside that payload on the input shape.

```smithy
use smithy.api#httpPayload
use smithy.api#nestedProperties

structure CreateWidgetInput {
    @httpPayload
    @nestedProperties
    body: WidgetCreateRequest
}

structure WidgetCreateRequest {
    @required
    name: String
}
```

Without `@nestedProperties`, a lone `@httpPayload` member remains a normal document body whose wire type is the payload member itself (wrapped in the input shape as usual).

## Application wiring

The generated HTTP layer owns FastAPI routing and wire conversion. Your application owns business behavior:

1. Implement the generated protocol class for each route group.
2. Construct generated service adapters with your dependencies, such as repositories or configuration.
3. Pass those implementations to the generated app factory or service registry.
4. Keep mapping between HTTP models and database models in hand-written code.

This keeps generated files replaceable and avoids editing generated route modules.

## WebSockets

Smithplates supports bidirectional WebSocket endpoints on `@httpService` operations via `@websocket`.

| Side | Language | What you get |
|------|----------|--------------|
| Server | Python / FastAPI | `websocket_routes.py` — handler protocol + router factory |
| Client | Python | `client/websocket_client.py` (depends on the `websockets` package) |
| Client | TypeScript | `clients/websocketClient.ts` (native browser/`WebSocket` API) |

REST route and REST client generation **skip** `@websocket` operations; they are handled only by these WebSocket artifacts.

### 1. Model the endpoint

Annotate the operation with `@websocket`, an `@http` binding (the `uri` is the WebSocket path), and at least one `@tags` value. The operation **input** is the message shape(s) the server receives from the client; the **output** is what the client receives from the server. Prefer unions (or structures of optional members) when multiple message types flow in each direction.

Path labels on the input (`@httpLabel`) become path parameters on the WebSocket URI (for example `/streams/{streamId}/events`).

```smithy
use smithplates.codegen.http#websocket

@tags(["chat"])
@http(method: "GET", uri: "/chat", code: 200)
@websocket
operation ChatStream {
    input: ClientMessage
    output: ServerMessage
}

union ClientMessage {
    join: JoinRoom
    leave: LeaveRoom
    ping: Ping
}

union ServerMessage {
    welcome: Welcome
    roomJoined: RoomJoined
    pong: Pong
    error: ServerError
}
```

Configure `smithplates.<language>.http.server` and/or `http.client` as usual ([Configuration](configuration.md)); no separate WebSocket flag is required. Enabling HTTP codegen for a model that declares `@websocket` is enough.

### Python handshake authentication

Declare `@httpBearerAuth` on the service. WebSocket operations inherit it just
like REST operations. If the service defines several schemes, select only
`@auth([httpBearerAuth])` on the socket operation.

| Operation | Handshake | Handler argument |
| --- | --- | --- |
| Required bearer | One valid `Authorization: Bearer …` header | `auth: AuthContext` |
| `@optionalAuth` with bearer | Valid header or no header | `auth: AuthContext \| None` |
| `@auth([])` | No provider or verifier call | No `auth` argument |

Pass `auth_provider=provider` to the generated Python WebSocket client. It
resolves a credential on every connection attempt and fails before network I/O
if a required credential is unavailable. Use `wss://` for remote connections.
Sending credentials requires `websockets>=17.4` to strip `Authorization` on
cross-origin redirects. Older versions can still open anonymous connections.
Python generation rejects ambiguous auth keys: keep Smithy operation names and
their snake-case aliases distinct across REST and WebSocket operations.

Configure the FastAPI app with the same `AuthVerifier` used for REST through
`create_app` or `configure_services`. The router verifies once before accepting,
then passes the resulting context to each handler call. Invalid, duplicate or
malformed credentials cause a pre-accept close (HTTP 403), even for optional
auth. Applications own resource authorization and session revocation.
On authenticated handlers, the `{auth}` path label becomes `auth_label`
(with trailing underscores as needed). `auth` carries the verified context.

### 2. Implement the server (Python / FastAPI)

Smithplates emits `<sourceOutputDir>/<smithy namespace>/websocket_routes.py` with:

- a `WebsocketHandlers` protocol — one `async` method per `@websocket` operation;
- `build_websocket_router(handlers)` — returns a FastAPI `APIRouter` to mount on your app;
- `send_<operation>_message(websocket, message)` helpers — serialize typed outbound messages.

Wire it like this:

1. Implement `WebsocketHandlers` in hand-written application code.
2. Call `app.include_router(build_websocket_router(handlers))` when constructing the FastAPI app.
3. In each handler, read the typed inbound `message`, perform your logic, and call `send_<operation>_message` (or send on the live `WebSocket`) for outbound frames.

Handlers receive the FastAPI `WebSocket`, any path-label arguments, and (when the operation has input messages) a validated inbound message. The generated router accepts the connection, loops over inbound frames, and dispatches each one to your handler.

For member messages, use the generated `TypedDict` keys in Python. For example, `id_` and `sent_by` serialize as `id` and `sentBy` for Smithy members `id` and `sentBy`. An explicit `@jsonName("sent-by")` overrides `sentBy` on the wire. The router maps these JSON keys back to Python keys before dispatch. Path labels stay out of the frame.
With `extra_fields: "allow"`, the router rejects extra keys that would overwrite Python members, even when the corresponding wire key is absent.

Python HTTP structure and union models also honor `@jsonName`, including nested frames. For example, `@jsonName("ping-request") Ping: Ping` uses `"ping-request"` in JSON and `.Ping` in Python. Pass wire keys to `model_validate` and use `model_dump(by_alias=True)` when serializing manually.
REST bodies with multiple payload members use these JSON keys. Single payloads stay unwrapped. `@httpHeader` sets the HTTP header name independently of the model alias.

Reference implementation: [`example/python/src/server/`](../../example/python/src/server/) (`PetEventsHandlers` + `build_websocket_router` in `app.py`) against [`PetEvents`](../../example/petstore-smithy-spec/petstore/api/api.smithy) in the petstore Smithy model.

### 3. Use a generated client

**Python** — construct `<Service>WebsocketClient(base_url=...)`, then `async with await client.connect_<operation>(...) as conn:` (path labels become method arguments). Use `await conn.send(...)`, `await conn.receive()`, `async for message in conn:`, and `await conn.close()`.

**TypeScript** — construct `<Service>WebsocketClient({ baseUrl })`, then `client.connect<Operation>(...)`. The connection exposes `send`, `onMessage`, `onClose`, `onError`, and `close`. `onError` forwards the native browser `Event`; reconnect and close policy remain consumer-owned.

Message payloads use the same generated models as the rest of the HTTP API (Pydantic in Python, typed models in TypeScript).

### Limits and OpenAPI

- Bundled WebSocket **server** generation is Python/FastAPI only.
- `@websocket` is **not** removed by `stripSmithplatesHttpCodegenTraits`. Keep WebSocket operations out of OpenAPI projections, or filter them yourself — see [Integration](integration.md#openapi-projection-transforms) and [OpenAPI](openapi.md).
- Golden coverage: `templates/python/tests/http-*-websocket-*` and `templates/typescript/tests/http-*-websocket-*`.

## Problem details

Use `@httpProblem` on Smithy error structures when generated HTTP code should expose
[RFC 9457](https://datatracker.ietf.org/doc/html/rfc9457) problem detail responses.
This is the recommended way to model HTTP errors: you declare a Smithy error structure
with trait defaults, and smithplates generates exception classes, Pydantic error
models, and FastAPI handlers that serialize `application/problem+json`.

Smithplates emits a shared base model **`HttpProblem`** once per codegen run under
`{rootNamespace}/smithplates/codegen/http/` (Smithy namespace `smithplates.codegen.http`,
aligned with the `@httpProblem` trait):

- Python: `http_problem.py`
- TypeScript: `httpProblem.ts`

Error structures annotated with `@httpProblem` extend `HttpProblem` in generated code.
You do **not** need to define your own RFC 9457 base type.

You may still define an ordinary structure named `Problem` (or any other name) in your
service namespace when it is unrelated to `@httpProblem`; it is generated like any
other model and does not collide with the bundled `HttpProblem` base.

`@httpProblem` can:

- materialize a matching `@httpError` status code during Smithy model transformation;
- generate exception classes for application code to raise;
- emit `application/problem+json` response handling;
- carry a stable problem `type`, `title`, and optional default `detail`.

Example:

```smithy
use smithplates.codegen.http#httpProblem
use smithy.api#error

@error("client")
@httpProblem(
    code: 404,
    type: "https://example.com/problems/widget-not-found",
    title: "Widget not found"
)
structure WidgetNotFound {
    message: String
}
```

Generated `@httpProblem` error models extend `HttpProblem` and inherit RFC 9457
fields (`type`, `title`, `status`, `detail`, `instance`). Generated application code
raises the generated exception type; generated FastAPI handlers serialize the problem
response.

Smithplates also ships projection transforms for tools that expect only standard Smithy traits:

- `applyHttpProblemHttpError`
- `applyHttpServiceRestJson1`
- `stripSmithplatesHttpCodegenTraits`

See [OpenAPI](openapi.md) for projection usage.

## Reference example

- [Python petstore](../../example/python/) — SQL + FastAPI server + httpx client + adapters, including the `@websocket` `PetEvents` endpoint.
- [TypeScript petstore client](../../example/typescript/) — fetch client against the shared petstore Smithy model (includes the generated WebSocket client module when present).
