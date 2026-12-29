# HTTP plugin

Define the wire contract once in Smithy. Generate the routes or clients
you need, then implement the application code **outside** the output tree.
For a first build, use the [FastAPI quickstart](getting-started.md#http-quickstart).
This guide uses the [Rust generator](rust-run.md).

| To… | Start here | You supply |
| --- | --- | --- |
| Serve a REST API | [FastAPI wiring](#application-wiring) | Route-group implementations, dependencies, identity checks and error policy |
| Call the API from Python | [HTTPX or HTTPX2](#generated-client-output) | A matching transport, its lifetime, the base URL and credentials |
| Call it from TypeScript | [Fetch or axios](#typescript--fetch-or-axios) | The base URL, HTTP implementation and browser environment for sockets |
| Call it from Rust | [Async reqwest](rust-http-client.md) | A crate, Tokio runtime and a model within the supported subset |
| Exchange messages | [WebSockets](#websockets) | Server handlers, client connection management and reconnect policy |
| Publish separate Python packages | [Split HTTP output](#split-http-output) | Distribution boundaries and dependencies on shared models and runtime |

For an existing service, jump to [wire bindings](#bind-path-query-headers-and-body),
[validation](#python-request-validation), [authentication](#authentication),
[signatures](#signed-request-payloads), [streaming](#binary-and-streaming-payloads)
or [errors](#problem-details).

## Modeling

1. [Import the trait models](rust-run.md#run-with-java-smithy) during Smithy
   assembly. Add `use` statements for the Smithplates traits you apply.
2. Put wire models in an API namespace. Keep database tables and domain
   objects separate; [map between them in your application](integration.md).
3. Mark a versioned service with `@httpService`. Give every operation a
   method, URI, success status and route tag. Use structures or `Unit` for
   REST input and output. You can also attach operations through Smithy
   resources, including nested resources. Bind resource identifiers to the
   declared names, for example with `structure GetItemInput for Item`.

### Route groups

The **first** operation tag selects the route group, Python protocol and
client module. Other tags don't create extra routes. Choose groups you can
implement and deploy together.

For example, save this as `model/api.smithy` for a project with the trait
imports above. It matches the `WidgetApi` used in the quickstart.

```smithy
$version: "2.0"
namespace example.api

use smithplates.codegen.http#httpService

@httpService
service WidgetApi {
    version: "1"
    operations: [HealthCheck]
}

@readonly
@tags(["system"])
@http(method: "GET", uri: "/health", code: 200)
operation HealthCheck {
    output: HealthCheckOutput
}

structure HealthCheckOutput {
    status: String
}
```

`system` gives you `apis/system_api_base.py` on the server and
`client/system_client.py` on an async Python client. `HealthCheck` becomes
`health_check()` in Python and `healthCheck()` in TypeScript. Nothing
returns `"ok"` until you [implement the method](#application-wiring).

### Trait cheat sheet

Use the [HTTP trait definitions](../../rust/traits/models/smithplates.codegen.http.smithy)
alongside Smithy HTTP bindings. Don't apply two transport bindings to the
same member.

| Where | Trait | Effect |
| --- | --- | --- |
| Service | `@httpService` | Select HTTP generation. `serialization` defaults to `"json"`, the only supported format. |
| Operation | `@http`, `@tags` | Set method, absolute path starting with `/`, success status and group. |
| Input member | `@required @httpLabel` | Substitute the matching `{memberName}` in the path. |
| Input member | `@httpQuery("name")` | Send a query key. Lists repeat the key. |
| Input or output member | `@httpHeader("X-Name")` | Move the value to a header instead of the JSON body. |
| Input or output member | `@httpPayload` | Bind the sole body member. Header siblings are allowed, as are input labels and queries. |
| Structure payload member | `@nestedProperties` | [Send the target at the document root](#nested-payload-bodies). |
| Structure or union member | `@jsonName("wire-key")` | Override its JSON name, not its HTTP header name. |
| Output structure | `@httpStaticHeader(name: "X-Version", value: "1")` | Add a fixed response header. |
| Error structure | `@error` with `@httpError` or `@httpProblem(code: …)` | [Bind an error status](#problem-details) and optionally send RFC 9457 details. |
| Service or operation | `@auth` | [Select authentication alternatives](#authentication). |
| Operation | `@optionalAuth` | Allow a request without credentials. Reject invalid credentials. |
| Required REST input payload | `@signedBy("proof")` | [Verify the original bytes](#signed-request-payloads) in Python. |
| Operation | `@websocket` | Use the `@http` path for a [socket](#websockets), not a REST route. |

## Configuration

Choose the [target and runtime dependencies](support.md#http-bindings-and-runtime-requirements).
For the widget example, save this as `settings.json` to generate a Python
server, both Python REST modes and a TypeScript fetch client. Omit the
language or side you don't need. See [HTTP settings](configuration.md#http-settings)
for defaults, framework names and package overrides.

```json
{
  "python": {
    "http": {
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx", "mode": "both" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  },
  "typescript": {
    "http": {
      "client": { "httpLibrary": "fetch" },
      "outputs": [
        { "sourceOutputDir": "typescript/src/generated", "testOutputDir": "typescript/tests" }
      ]
    }
  }
}
```

[Run the generator](rust-run.md) into a clean directory. Resolve paths
relative to `--output` or the Smithy alias directory, normally
`build/smithy/source/smithplates/` for `run::smithplates`. Put `src/`,
**not** `src/generated/`, on the Python import path. Configure TypeScript
to resolve imports starting with `generated/` under `typescript/src/`.

### Output entries

Keep one entry if you ship models and services together. Each service gets
its own directory inside its Smithy namespace; models stay in their defining
namespace so services can share them. Don't create a `packageName` override
just to separate services.

To deploy services separately, use one entry per destination. Prefer full
IDs if simple service names repeat.

**Fragment — replace `python.http.outputs`** for two services:

```json
[
  { "services": ["ServerApi"], "sourceOutputDir": "server/src/generated", "testOutputDir": "server/tests" },
  { "services": ["RunnerApi"], "sourceOutputDir": "runner/src/generated", "testOutputDir": "runner/tests" }
]
```

Each tree now contains the configured sides for its service plus their
dependencies. To share dependencies between distributions, split by target
instead. Check the [filter and collision rules](configuration.md#output-entry-fields)
before combining entries.

### Split HTTP output

For independently installed Python clients and servers, generate separate
model and runtime distributions too. This `settings.json` assumes one
service, `example.catalog#Catalog`, with all shapes in `example.catalog`.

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

1. Install `catalog-client` **or** `catalog-server` with `catalog-models`
   and `shared-runtime`, or put those three roots on the import path.
   The empty `rootNamespace` means imports start with `example` or
   `smithplates`. `namespacePackages` omits the shared namespace initializer
   but keeps the `client/` and `apis/` initializers.
2. Check that the models include the service's `model_validation.py`.
   If you reference other namespaces, omit `namespaces` or include every
   required model namespace **and** the service namespace.
3. Package shared bindings, auth and validation helpers, `HttpProblem` and
   enabled [telemetry helpers](python-opentelemetry.md) from the runtime
   tree. Test each distribution in its own environment: the client should
   import `example.catalog.catalog.client.client_registry`, the server
   `example.catalog.catalog.app_factory`.

To generate a write-only server, use the following **fragment — one
`python.http.outputs` entry**:

```json
{ "services": ["Catalog"], "tags": ["write"], "targets": ["server"], "sourceOutputDir": "writer" }
```

Only matching operations appear in the factory, protocols and bindings.
No match emits no files for the entry. Two subsets of one service still
use the same import paths; install them separately. To choose groups at
startup instead, use [optional route groups](python-fastapi-routing.md).

For [additional templates](configuration.md#custom-codegen-outputs), put
service-bound model helpers in `models/` under `additionalTemplatesDirectory`.
An override keeps the original target even through a chain of overrides.

### Python model imports

When [migrating](rust-migration.md), regenerate models, runtime, servers
and clients together in a **clean** tree. Replace the old generated tree
rather than overlaying it: importing a stale `__path__.py` replaces the
package search path and can break later submodule imports.

Update direct imports for these Smithy shapes. For namespace `sample` and
the default import root, the changes are:

| Shape | Previous module and class | New module and class |
| --- | --- | --- |
| `sample#__path__` | `__path__.__path__` | `model__path__.__path__` |
| `sample#__name__` | `__name__.__name__` | `__name__.Model__name__` |
| `sample#__file__` | `__file__.__file__` | `__file__.Model__file__` |

**Fragment — application imports** when no generated names collide:

```python
from generated.sample.model__path__ import __path__ as PathModel
from generated.sample.__name__ import Model__name__ as Name
from generated.sample.__file__ import Model__file__ as File
```

For `__path__`, only the filename changes. For `__name__` and `__file__`,
only the class changes so it won't hide a module attribute. Smithplates
checks class names and file stems across the full projection **before**
applying output filters. It appends `_` until the new name is free.

**Fragment — alternate imports** when a separate `Model__file__` already
exists:

```python
from generated.sample.__file__ import Model__file___ as File
from generated.sample.model__file__ import Model__file__
```

If `model__path__.py` is taken, look for `model__path___.py` and so on.
Smithy wire names, response lookup keys and SQL output don't change.
Run the [standalone type check](python-client-bindings.md#standalone-type-checking)
and import a nested package to catch stale modules.

## Generated server output

For the widget example, open `src/generated/example/api/widget_api/`.
Start with the protocol, not the generated route function.

| File relative to the service | What to do with it |
| --- | --- |
| `apis/system_api_base.py` | Implement `SystemApiServiceProtocol` in your application. |
| `apis/system_api.py` | Check how FastAPI binds `/health` and dispatches to your method. |
| `app_services.py`, `app_factory.py` | Build `ApiServices` and configure an existing app or create one. |
| `operation_bindings.py`, `api_response.py` | Check the status, headers and body selected for a result. |
| `api_exceptions.py`, `api_exception_handler.py` | Raise service errors and choose your fallback handlers. |
| `websocket_routes.py` | Register socket handlers separately from REST. |

The shared `HealthCheckOutput` model lives **one level up** in
`example/api/health_check_output.py`. In combined output, keep `bindings.py`
and `request_validation.py` under `smithplates/codegen/http/` with the models.
The server uses `body_validation.py`, `server_auth.py` and FastAPI; the
client uses `client_auth.py` and doesn't require FastAPI.

## Application wiring

1. Implement each route group's async methods with the parameter names in
   its `*_api_base.py`. Inject your own repositories, configuration and
   authorization checks into these implementations.
2. Pass them to `ApiServices`. Use `create_app` for a new app, or
   `configure_services` once at startup to mount REST on an existing app.
3. Install your exception policy. `create_app` takes a fallback handler;
   `configure_services` alone does **not** install it. On a host app call
   `configure_fallback_exception_handlers(app, handler)` or register your own
   handlers, including any [service errors](#problem-details).

For the example above, save this as `app.py` outside `src/generated/`:

```python
from fastapi import FastAPI
from generated.example.api.health_check_output import HealthCheckOutput
from generated.example.api.widget_api.apis.system_api_base import SystemApiServiceProtocol
from generated.example.api.widget_api.app_factory import configure_services
from generated.example.api.widget_api.app_services import ApiServices

class SystemApi(SystemApiServiceProtocol):
    async def health_check(self) -> HealthCheckOutput:
        return HealthCheckOutput(status="ok")

app = FastAPI()
configure_services(app, ApiServices(system_api=SystemApi()))
```

The host now serves `GET /health` using FastAPI's own exception handlers.
Use the following client check to exercise both generated sides in process.
For files, custom statuses or partial servers, see
[FastAPI routing](python-fastapi-routing.md).

## Generated client output

### Python / HTTPX or HTTPX2

Import the registry and route clients from the service's **`client/`**
package, not from the model namespace. For `mode: "both"` you get both rows:

| Mode | Registry and factory | Example group module | Transport you open and close |
| --- | --- | --- | --- |
| Async | `client_registry.create_api_clients` | `system_client.py` | `AsyncClient` |
| Sync | `sync_client_registry.create_sync_api_clients` | `system_sync_client.py` | `Client` |

With the generated `src/` on your import path, save this beside `app.py`
as `check_client.py` and run `python check_client.py`:

```python
import asyncio
import httpx
from app import app
from generated.example.api.widget_api.client.client_registry import create_api_clients

async def check() -> None:
    transport = httpx.ASGITransport(app=app)
    async with httpx.AsyncClient(transport=transport) as http:
        clients = create_api_clients(http, base_url="http://test")
        result = await clients.system_client.health_check()
        assert result.status == "ok"
        print(result.status)

asyncio.run(check())
```

Expect `ok`. The server sent HTTP 200 with `{"status":"ok"}`; the generated
client returned `HealthCheckOutput`, not a raw response. Against a running
server, drop the ASGI transport and pass the server URL to the factory.
For sync calls, use `with`, `Client`, `create_sync_api_clients` and no
`await`. For HTTPX2, use `httpx2` throughout. Don't mix library clients,
transports, responses or exceptions.

`client/operation_bindings.py` and `client/client_response.py` map statuses
to typed values. **Modeled errors can be return values.** Check the
[response and exception rules](python-client-bindings.md#handle-errors-at-the-call-site)
before using the result. `client/websocket_client.py` stays async even
for a sync REST client.

### TypeScript / fetch or axios

For `WidgetApi`, import `createApiClients` from
`generated/example/api/widgetApi/client/clientRegistry`. That directory
also contains `operationBindings.ts` and `clientResponse.ts`. The route
clients live in **`clients/`** (plural), including `systemClient.ts` and
`websocketClient.ts`. Models such as `healthCheckOutput.ts` stay in the
namespace above `widgetApi/`.

**Fragment — application module.** Call `checkHealth` with the base URL
of your running widget service:

```typescript
import { createApiClients } from "generated/example/api/widgetApi/client/clientRegistry";

export async function checkHealth(baseUrl: string) {
  const clients = createApiClients(baseUrl);
  const result = await clients.systemClient.healthCheck();
  console.log(result.status);
}
```

Expect `ok`. With fetch, pass a custom implementation as argument two.
The client binds native fetch to `globalThis` so `window.fetch` also works
in Firefox. A pre-bound function keeps its receiver. For axios, pass your
axios instance as argument two or use the default. Choose fetch for
[modeled auth](#authentication). Treat an empty success as `void`. Fetch
passes modeled error responses to the generated parser. By default axios
rejects non-2xx statuses first; configure your instance's `validateStatus`
to accept the modeled statuses if you want the parser to handle them.

## Bind path, query, headers and body

Declare input headers first, then labels in URI order, then queries to
avoid an ordering warning. Use a required scalar for every URI label, with
the exact Smithy name. Use at most one greedy label (`{key+}`), targeting
a string. Don't reuse a query name or header name on the same input.
Query keys are case-sensitive; header names are not.

**Fragment — add `UpdateShelf` to your Smithy service's operations** and
define these shapes:

```smithy
@tags(["warehouse"])
@http(method: "POST", uri: "/shelves/{shelfId}", code: 200)
operation UpdateShelf {
    input := {
        @required @httpLabel shelfId: String
        @required @jsonName("item-text") text: String
        itemCount: Integer = 5
    }
    output: ShelfSkuOutput
}

structure ShelfSkuOutput {
    @required shelfId: String
    @required sku: String
}
```

For a Python client, `update_shelf("1", "hi", None)` sends:

```http
POST /shelves/1 HTTP/1.1
Content-Type: application/json

{"item-text":"hi"}
```

FastAPI calls `update_shelf(shelf_id="1", text="hi", item_count=5)`.
Return a `ShelfSkuOutput` from your implementation. The response JSON
uses `shelfId`, not `shelf_id`.

With path, header or query bindings, Python passes the remaining body
members as separate method arguments. Multiple members use a single JSON
object. A single member goes on the wire **unwrapped**: for a string `sku`,
send `"w"`, not `{"sku":"w"}`. String payloads also accept UTF-8
`text/plain`. Bound response headers stay out of JSON.

Pass original labels, not percent-encoded strings. Python clients reject
`.` and `..` as complete segments, including in upload keys. ASGI decodes
`%2F` before routing; use a greedy label for a value containing `/`.
If two flattened members such as `proofValue` and `proof_value` map to
the same Python name, rename one in Smithy. Update references such as
`@signedBy`, but keep the wire header if needed. Modeled `request` and
`services` keep their keywords; FastAPI renames its injected arguments.
`self` becomes `self_`. If `auth` is taken, the auth context uses `auth_`
with further underscores as needed.

## Nested payload bodies

To accept a structure at the JSON root but keep an outer operation input
in your Python service protocol, annotate the sole payload member with
`@nestedProperties`.

**Fragment — Smithy model** for a `CreateWidget` operation whose input
is `CreateWidgetInput`:

```smithy
structure CreateWidgetInput {
    @required @httpPayload @nestedProperties body: WidgetCreateRequest
}

structure WidgetCreateRequest {
    @required name: String
}
```

| At this point | Value |
| --- | --- |
| Python client argument | `body=WidgetCreateRequest(name="lamp")` |
| HTTP request body | `{"name":"lamp"}` |
| FastAPI handler argument | `create_widget_input=CreateWidgetInput(body=WidgetCreateRequest(name="lamp"))` |

Without `@nestedProperties`, this body-only input uses the outer document,
`{"body":{"name":"lamp"}}`. If you add label, header or query siblings,
the payload is still the wire body, but Python dispatches separate
arguments as in [mixed bindings](#bind-path-query-headers-and-body).
An optional nested payload accepts omission or JSON `null` as `None`.

## Python request validation

FastAPI checks path labels, headers, queries, bodies and incoming WebSocket
messages before calling your implementation. Shared models and clients
don't apply **request-only** constraints when parsing responses.

**Fragment — Smithy request model:**

```smithy
@range(min: 1, max: 100)
integer Quantity

structure Order {
    @required @length(min: 1, max: 32) sku: String
    quantity: Quantity = 1
    expedited: Boolean = false
}
```

Send `{"sku":"w"}`. Your handler gets `quantity=1` and `expedited=False`.
Send `quantity` as `null`, `0`, `101` or, with strict JSON validation,
`"2"` and expect 422 without dispatch.

| Rule | What FastAPI checks |
| --- | --- |
| `@range`, `@length` | Inclusive bounds; either end may be absent. Length covers strings, blobs, lists and maps. A member's trait takes precedence over the same trait on its target. |
| `@pattern`, `@uniqueItems` | Python `re` supports lookarounds. Duplicate list values fail without reordering the list. |
| Nested values | Checks descend through structures, unions, list elements and map keys and values. Sparse body and frame lists retain nulls; repeated query values must be non-null. |
| Omission | Scalar, enum and empty collection defaults apply even to required members. Collections are fresh per instance or frame. A whole document can be absent when every field is optional or defaulted. Path labels stay mandatory. |
| Explicit null | Does not select a default. A defaulted body sent as null fails. A Python client can pass `None` to omit a defaulted body argument; the protocol sees the concrete value. |

Use [server validation settings](configuration.md#http-settings) to permit
coercion or change unknown-field handling. Strict mode checks JSON primitives
and `intEnum`; headers, queries and labels still decode from text. Unknown
fields are ignored by default; `allow` retains them and `forbid` rejects them.
The generated fallback `handle_validation_error` returns a generic 422
problem without echoing input. A custom handler gets the original exception.
Invalid frames after acceptance close the socket with 1008 and no reason.

### Python binding options

- [Require nullable keys or enforce model policies on both sides](python-model-policies.md).
- [Handle JSON roots, request presence, multipart files, repeated timestamps and alternate 204 responses](python-client-bindings.md).
- [Mount selected route groups or return a native FastAPI response](python-fastapi-routing.md).

## Authentication

Define schemes on the service and order the alternatives with `@auth`.
An operation-level `@auth` replaces the inherited selection. Use
`@optionalAuth` to accept an absent credential, not to ignore an invalid
one. Reserve `@auth([])` for deliberately public operations.

**Fragment — Smithy service** with `Profile` and `PublicStats` already
defined as HTTP operations:

```smithy
use smithplates.codegen.http#httpService
use smithplates.codegen.http#httpCookieAuth

@httpService
@httpBearerAuth
@httpCookieAuth(name: "__Host-session")
@auth([httpBearerAuth, httpCookieAuth])
service DashboardApi {
    version: "1"
    operations: [Profile, PublicStats]
}

apply Profile @optionalAuth
apply PublicStats @auth([])
```

| Scheme on the service | Where the credential travels |
| --- | --- |
| `@httpBearerAuth` | `Authorization: Bearer …` |
| `@httpApiKeyAuth(name: "X-Key", in: "header", scheme: "Key")` | `X-Key: Key …`; omit `scheme` for a bare value |
| `@httpApiKeyAuth(name: "key", in: "query")` | Query parameter `key`; no prefix allowed |
| `@httpCookieAuth(name: "__Host-session")` | Named cookie. The scheme reserves the `Cookie` header. |

Generation rejects unsupported schemes, references to unconfigured
schemes and collisions with modeled input bindings. Two schemes can share
a header only with distinct nonempty prefixes. Don't override bundled
artifacts or replace the template root for authenticated operations.
Authenticated axios calls and authenticated TypeScript WebSockets are
unsupported. For Rust use [reqwest credentials](rust-http-client.md#credentials).

### Verify callers on FastAPI

Pass `auth_verifier=` to `create_app` or `configure_services` for a
service that defines auth. Implement the generated `AuthVerifier` protocol:
`async def verify(self, credential: AuthCredential) -> object | None`.
Inspect `credential.scheme_id` and
`credential.value`; return your identity on success or `None` to reject
that alternative. You decide what that identity may do.

| Test request | Expected dispatch |
| --- | --- |
| Valid credential | The first verified alternative supplies `auth: AuthContext` with `scheme_id` and `identity`. |
| No credential, protected route | 401; no handler call. |
| No credential, optional `Profile` | Handler receives `auth=None`. |
| Malformed or rejected credentials with no valid alternative | 401, even on `Profile`. Duplicate values for one credential are ambiguous and rejected. |
| Public `PublicStats` | No auth argument or verifier call. |

### Supply credentials on clients

- **Python:** pass `auth_provider=` to `create_api_clients` or
  `create_sync_api_clients`. Implement `resolve_auth(scheme_id)` returning
  `AuthCredential(scheme_id, value)` or `None`. Use the raw value, not the
  `Bearer` prefix. The client tries alternatives in order, can supply a
  cookie explicitly and raises `RuntimeError` before I/O if required auth
  has no usable credential.
- **Fetch:** pass `createApiClients(baseUrl, fetch, provider)`. Implement
  `resolveAuth(schemeId)` returning `{ schemeId, value }`, `null` or
  `undefined` for bearer or API keys. Cookie auth sets
  `credentials: "include"` and leaves `HttpOnly` cookies to the browser.
  The client doesn't read or synthesize them. Without a usable alternative
  or a browser cookie scheme, required auth fails before sending.

## Signed request payloads

Use `@signedBy` when the Python server must verify the **exact body bytes**
before decoding them. Only bundled FastAPI and HTTPX/HTTPX2 support it,
without template overrides. You own the algorithm, keys and replay policy.
The signature covers neither headers nor the URL.

**Fragment — Smithy REST input** for a `Receive` operation:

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

1. Reference the **Smithy member name**, `proof`, not `X-Signature`.
   Use a required string header, query or label sibling and one required,
   non-streaming payload. Don't reuse a signed input as a response, error
   or socket message. For a single path segment use a URL-safe proof such
   as Base64url; only a greedy label allows `/`.
2. On the client, pass `signature_signer=` to the registry or signed
   route-group client. Implement `def sign(self, payload: bytes) -> str`.
   The registry forwards the signer only to groups that need it. An
   injected signer takes precedence over an explicit `proof`; without
   one, supply `proof` yourself. The client signs the bytes it sends.
3. On the server, pass `signature_verifier=` to `configure_services` or
   `create_app`. Implement the `SignatureVerifier` protocol:
   `async def verify(self, signature: str, payload: bytes) -> bool`.
   Ordinary authentication runs first. Missing, blank,
   duplicate or rejected proofs and a missing verifier return 401.
4. Verify that a valid signed `{"message":"ready"}` reaches your handler
   as `proof` and a typed `Notification`. A verified but invalid JSON body
   returns 422. A buffered request over the [size limit](#binary-and-streaming-payloads)
   returns 413. FastAPI documents the body and required proof in OpenAPI.

### Preserve signed values

| Input | Wire and validation behavior |
| --- | --- |
| JSON model | The client omits untouched defaults, sends explicitly supplied defaults (even empty collections), preserves explicit nulls and retained extras, and sends populated default lists or maps edited in place. An extra named like a Python field doesn't supply its wire alias. |
| Defaulted payload | Pass `None` to sign and send zero bytes, including for strings and enums. FastAPI verifies those bytes before validating the default. Non-null timestamp, document and blob defaults aren't supported. `@default(null)` clears an inherited default; the payload remains required. |
| `Document` | Top-level JSON `null` fails with 422, including for named documents. The OpenAPI schema excludes only root null. Nested nulls are allowed. |
| String | Clients send a JSON string. FastAPI also accepts UTF-8 `text/plain`; quotes are literal and an empty text body is an empty string. |
| Numbers | Modeled `BigDecimal` retains precision through nested range checks and dispatch, even outside float range. `Document` and retained extra numbers remain Python `int` or finite `float` and serialize as numbers. |

Clients raise `ValueError` before signing or sending non-finite JSON
numbers or unpaired Unicode surrogates, including keys, nested models and
extras. FastAPI returns 422 for invalid UTF-8, malformed JSON, bare `NaN`,
`Infinity` or `-Infinity` at any depth, unpaired surrogates (even in
overwritten values), overflow in `Float`, `Double` or `Document`, and
constraint violations.

## Binary and streaming payloads

For raw bytes, bind a blob with `@httpPayload`. Set `@mediaType` on the
blob or use the default `application/octet-stream`. Even
`@mediaType("application/json")` preserves bytes and whitespace. Sign a
buffered input blob with `@signedBy` to verify without parsing. Python
supports static response headers, including a `Content-Type` override,
but not dynamic header members alongside a blob response. Bundled
TypeScript and Rust clients reject blob payloads.

| Task | What to pass or check |
| --- | --- |
| Limit buffered inputs | FastAPI limits signed and buffered blob requests to **1 MiB** by default. Pass nonnegative `max_body_bytes=` to `configure_services` or `create_app`. Excess returns 413. |
| Omit an optional blob | Pass `None`. The client omits the body and removes `Content-Type` even with a client default. FastAPI treats an empty untyped body as `None`. |
| Send zero bytes deliberately | Pass `b""`. The request includes `Content-Type`; the blob still has to meet `@length`. |
| Send a file part instead of raw bytes | Use [multipart binding](python-client-bindings.md#multipart-file-upload) on the Python client. |

For **signed or binary operations**, bind queries with `@httpQuery`, not
URI literals. Explicit values [override client query defaults](python-client-bindings.md#repeated-timestamp-queries).
For signed or raw blob inputs, leave `Content-Type`, `Content-Length` and
`Transfer-Encoding` to the transport, even for optional blobs. Don't bind
them via input members or active auth. With client tracing, `traceparent`
and `tracestate` are also reserved on signed or binary operations,
including for proofs and API keys. This restriction doesn't affect query
keys or metrics-only clients.

### Stream an archive

**Fragment — Smithy model** for `Upload` input and `Download` output:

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

FastAPI handlers consume and return async byte iterables. A request stream
is read as you iterate; the buffered limit doesn't apply. For `@length`,
the server checks the maximum before yielding each chunk and the minimum
at EOF. Consume the stream fully to check the minimum.

Mark streams `@required` or use `@default("")` for an omissible input.
An omitted stream gives the handler `None`; an explicitly typed empty
stream gives it an iterable. Without `Content-Type`, the server reads one
chunk to detect omission.

**Fragment — async Python route-group client** with an async byte source
and sink, no modeled errors and no other parameters:

```python
await client.upload(archive=source)
async with client.download() as chunks:
    async for chunk in chunks:
        await sink.write(chunk)
```

Read inside the context manager so early exit closes the response.
For sync methods, use ordinary iterables, `with` and `for`. For operations
with modeled errors, [check the returned type](python-client-bindings.md#handle-errors-at-the-call-site)
before iterating.

## Problem details

Choose **where** to declare an error. Put it in `operation.errors` if one
method can return it, or `service.errors` if it applies across the service.
Give each error structure `@error("client")` or `@error("server")` and
a status. Use `@httpError` for ordinary JSON or `@httpProblem` for
[RFC 9457](https://datatracker.ietf.org/doc/html/rfc9457).

**Fragment — Smithy error** for `errors: [WidgetNotFound]`:

```smithy
use smithplates.codegen.http#httpProblem

@error("client")
@httpProblem(
    code: 404,
    type: "https://example.com/problems/widget-not-found",
    title: "Widget not found",
    detail: "The requested widget does not exist."
)
structure WidgetNotFound {}
```

`code` supplies the status without `@httpError`. If you provide both,
they must agree. Without `code`, specify `@httpError`. Give `title` a
nonempty summary. Use an HTTPS documentation URL for `type`; it defaults
to `about:blank` and non-HTTPS service problem types trigger a warning.

| Where declared | In a Python FastAPI implementation |
| --- | --- |
| Operation | Return the error model in the protocol's result union, for example `return WidgetNotFound(detail="No such widget")`. The response binding picks 404. Don't raise a Pydantic model. |
| Service | Import `WidgetNotFoundApiError` from the service's `api_exceptions` and `raise WidgetNotFoundApiError(instance="/requests/42")`. Install the [fallback handlers](#application-wiring). You can override `detail` per occurrence. |

For the service example, the default handler returns **404** with
`Content-Type: application/problem+json` and this body:

```json
{
  "type": "https://example.com/problems/widget-not-found",
  "title": "Widget not found",
  "status": 404,
  "detail": "The requested widget does not exist.",
  "instance": "/requests/42"
}
```

The shared `HttpProblem` base lives under `smithplates/codegen/http/`
as `http_problem.py` or `httpProblem.ts`. An unrelated `Problem` model
in your namespace doesn't conflict. Python and TypeScript response parsers
return modeled error values; Rust uses [typed error variants](rust-http-client.md#responses-and-diagnostics).

Before exposing a server, implement `handle_unexpected` to return a
sanitized 500. The generated `DefaultFallbackApiExceptionHandler` includes
traceback text in unexpected-error details. Its validation response, in
contrast, doesn't echo rejected input.

## WebSockets

Use a separate socket handler and connection for a long-lived exchange.
The normal HTTP settings generate the socket modules automatically. REST
routers and REST client methods **skip** these operations.

### 1. Model the endpoint

**Fragment — add `ChatStream` to a `ChatApi` service** in namespace
`example`. Supply `@http` for the upgrade path and at least one `@tags`
value. The suppression covers Smithy's GET message-body check.

```smithy
use smithplates.codegen.http#websocket

@suppress(["HttpMethodSemantics"])
@tags(["chat"])
@http(method: "GET", uri: "/chat", code: 200)
@readonly
@websocket
operation ChatStream {
    input: ClientMessage
    output: ServerMessage
}

structure ClientMessage { @required text: String }
structure ServerMessage { @required reply: String }
```

Input describes messages **to** the server, output messages **to** the
client. Declare at least one direction. With Java Smithy, use structures
for operation input and output; nest a union or optional members for
different message kinds. For a route like `/streams/{streamId}/events`,
bind `streamId` with `@required @httpLabel`. Pass it when connecting, not
in each frame.

### Python handshake authentication

Use `@httpBearerAuth` on the service. If it has other schemes, select
only `@auth([httpBearerAuth])` on the socket. Other handshake schemes and
authenticated TypeScript sockets fail generation. Keep operation names
and their Python aliases distinct across REST and sockets.

| Selection | Opening handshake | Handler |
| --- | --- | --- |
| Required bearer | One valid `Authorization: Bearer …` | `auth: AuthContext` |
| Bearer with `@optionalAuth` | Valid header or no header | `auth: AuthContext \| None` |
| `@auth([])` | No provider or verifier call | No auth parameter |

Pass `auth_provider=` to the Python socket client. It resolves credentials
on each connection attempt and fails before I/O if required auth is
unavailable. Use `wss://` remotely. Sending credentials requires
`websockets>=17.4` so cross-origin redirects strip `Authorization`.
Anonymous connections can use `websockets>=15`.

Configure the same FastAPI `auth_verifier` as for REST. The router verifies
once before acceptance, then reuses the context for handler calls. A bad
or duplicate credential causes a pre-accept close (HTTP 403), even on
optional auth. The `{auth}` label becomes `auth_label` with underscores
added as necessary. You enforce resource permissions and session revocation.

### 2. Implement the server (Python / FastAPI)

Implement `WebsocketHandlers` from the service's `websocket_routes.py`.
Include the router once during app construction, separately from REST.

**Fragment — host app for the anonymous chat example**, with `app` already
created and generated imports rooted at `generated`:

```python
from fastapi import WebSocket
from generated.example.chat_api.websocket_routes import build_websocket_router
from generated.example.client_message import ClientMessage
from generated.example.server_message import ServerMessage

class Chat:
    async def handle_chat_stream(self, websocket: WebSocket, message: ClientMessage) -> None:
        reply = ServerMessage(reply=message.text)
        await websocket.send_text(reply.model_dump_json(by_alias=True))

app.include_router(build_websocket_router(Chat()))
```

The router accepts the socket and calls your handler for each validated
input message. With no message input, it calls your handler once with
the socket and any labels. Send output on the live `WebSocket`; generated
`send_<operation>_message` functions are local to the router factory,
not module imports.

When labels share an input with message members, use the generated
`TypedDict` keys. Python `id_` and `sent_by` map to JSON `id` and
`sentBy`. `@jsonName("sent-by")` overrides `sentBy`. With
`extra_fields: "allow"`, extra frame keys that would overwrite Python
members are rejected even without the corresponding wire key.

Nested structures and union variants honor `@jsonName` too: for
`@jsonName("ping-request") Ping: Ping`, the JSON key is `ping-request`
and the Python attribute is `.Ping`. Pass wire keys to `model_validate`
and serialize manually with `model_dump(mode="json", by_alias=True)`.

### 3. Use a generated client

**Fragment — async Python caller** with `socket_url` set to the running
server's base WebSocket URL:

```python
from generated.example.chat_api.client.websocket_client import ChatApiWebsocketClient
from generated.example.client_message import ClientMessage

client = ChatApiWebsocketClient(base_url=socket_url)
async with await client.connect_chat_stream() as conn:
    await conn.send(ClientMessage(text="hello"))
    assert (await conn.receive()).reply == "hello"
```

Expect `{"text":"hello"}` outbound and `{"reply":"hello"}` inbound on
`/chat`. For multiple replies use `async for message in conn`. Outside a
context manager, call `await conn.close()`.

For TypeScript, import `ChatApiWebsocketClient` from
`generated/example/chatApi/clients/websocketClient`. Call
`new ChatApiWebsocketClient(socketUrl).connectChatStream()` with a URL
**string**. Register `onMessage`, `onClose` and `onError`; each returns an
unsubscribe function. `onError` receives the native browser `Event`.
Use `send` only when the connection is open. Call `close()` when finished.
Your application decides when to reconnect.

### Limits and OpenAPI

Only FastAPI generates a socket server. Invalid JSON or model validation
failure after acceptance closes the connection with code 1008. For trace
propagation, distinguish [upgrade and message context](python-opentelemetry.md#websockets).

`smithplates --openapi` preserves `@websocket`; filter socket operations
before [OpenAPI staging](openapi.md) if they shouldn't appear. Staging
fills missing `@httpError` and `@restJson1` before removing selected
codegen traits. Run the OpenAPI plugin in a second build.

## Reference example

- [Python Petstore](../../example/python/src/server/) wires repositories,
  REST groups and `PetEventsHandlers` to the generated socket router.
- [TypeScript Petstore](../../example/typescript/) calls the same
  [Smithy API](../../example/petstore-smithy-spec/petstore/api/api.smithy)
  from a fetch client.
