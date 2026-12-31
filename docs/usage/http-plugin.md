# HTTP plugin

Define the wire contract in Smithy, generate the server or clients you
need, then implement your application **outside** the output tree.
For a first build, follow the [HTTP quickstart](../tutorials/http.md).
This guide uses its `WidgetApi` to connect FastAPI to a generated Python
client. For other clients, see [TypeScript Fetch or axios](typescript.md)
or [Rust clients and request bindings](rust-http-client.md).

| If you already have a service… | Start here |
| --- | --- |
| Change what goes on the wire | [Path, query, headers and body](#bind-path-query-headers-and-body) · [Python validation](#python-request-validation) |
| Protect an endpoint | [Authentication](#authentication) · [Signed requests](http/authentication.md#signed-request-payloads) |
| Transfer files or model errors | [Binary and streaming payloads](http/payloads.md#binary-and-streaming-payloads) · [Problem details](http/payloads.md#problem-details) |
| Exchange messages | [WebSocket handlers and clients](http/websockets.md) |
| Distribute models, clients and servers separately | [Split HTTP output](#split-http-output) · [Python model imports](#python-model-imports) |

## Modeling

1. [Import the trait models](rust-run.md#run-with-java-smithy) during
   Smithy assembly. Add `use` statements for the
   [HTTP traits](../../rust/traits/models/smithplates.codegen.http.smithy)
   you apply. Keep wire models in an API namespace and
   [map them to domain and database objects](integration.md) in your app.
2. Mark a versioned service with `@httpService`. Use the default
   `serialization: "json"`; it's the only supported format. List operations
   on the service or attach them through resources, including nested ones.
   Bind resource identifiers by their declared names, for example with
   `structure GetItemInput for Item`.
3. Give each operation an `@http` method, absolute path starting with `/`,
   success status and at least one `@tags` value. Use structures or `Unit`
   for REST input and output. Add `@websocket` only for
   [socket operations](http/websockets.md), which don't generate REST routes.

### Route groups

The **first** tag selects the route group, Python protocol and client
module. Other tags don't create extra routes. Choose groups you can
implement together.

For the examples below, use the [complete `model/api.smithy`](../tutorials/http.md#author-an-http-model)
without adding other operations. Its `HealthCheck` operation binds
`GET /health` to `@tags(["system"])`. That gives you
`apis/system_api_base.py` on the server and `client/system_client.py` on
the async Python client. The method is `health_check()` in Python and
`healthCheck()` in TypeScript.

## Configuration

Check the [runtime requirements](support.md#http-bindings-and-runtime-requirements).
For a FastAPI server and both Python REST modes, save this as `settings.json`.
Omit `server` or `client` if you need only one side. See
[HTTP settings](configuration.md#http-settings) for defaults and overrides.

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
  }
}
```

[Run the generator](rust-run.md) into a clean directory. Resolve paths
relative to `--output` or the Smithy alias directory, normally
`build/smithy/source/smithplates/` for `run::smithplates`. Put the
generated **`src/`**, not `src/generated/`, on the Python import path.

### Output entries

One Python entry can generate several services. Each gets a directory in its
Smithy namespace. Shared models stay in their defining namespace. You
don't need a `packageName` override to separate services.

To deploy services separately, use one entry per destination. Use full
IDs if simple names repeat. **Fragment — replace `python.http.outputs`**
for a model with `ServerApi` and `RunnerApi`:

```json
[
  { "services": ["ServerApi"], "sourceOutputDir": "server/src/generated", "testOutputDir": "server/tests" },
  { "services": ["RunnerApi"], "sourceOutputDir": "runner/src/generated", "testOutputDir": "runner/tests" }
]
```

Each tree includes the configured sides and their dependencies. To share
dependencies between distributions, [split by target](#split-http-output).
Check [filter and collision rules](configuration.md#output-entry-fields)
before combining entries.

## Bind path, query, headers and body

Apply at most one transport binding per member. Declare input headers
first, then labels in URI order, then queries to avoid an ordering warning.

| Binding | Wire contract |
| --- | --- |
| `@httpHeader("X-Name")` | Move a value out of the JSON body into a request or response header. Header names are case-insensitive. |
| `@required @httpLabel` | Bind a scalar to `{memberName}` using the exact Smithy name. At most one greedy label (`{key+}`), targeting a string. |
| `@httpQuery("name")` | Bind a case-sensitive query key. Lists repeat the key. Don't reuse a query or header name on the same input. |
| `@httpPayload` | Bind the sole body member. Header siblings are allowed, as are input labels and queries. For a structure at the root, see [`@nestedProperties`](http/payloads.md#nested-payload-bodies). |
| `@jsonName("wire-key")` | Override a structure or union member's JSON name, not its HTTP header name. |
| `@httpStaticHeader(name: "X-Version", value: "1")` | Add a fixed response header to an output structure. |

Bundled targets reject `@httpQueryParams`, `@httpPrefixHeaders` and
`@httpResponseCode`. Custom filesystem decks can still use these traits.

**Fragment — separate example.** Add `UpdateShelf` to a service's
operations and define these shapes:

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

The Python client call `update_shelf("1", "hi", None)` sends:

```http
POST /shelves/1 HTTP/1.1
Content-Type: application/json

{"item-text":"hi"}
```

FastAPI calls `update_shelf(shelf_id="1", text="hi", item_count=5)`.
Return a `ShelfSkuOutput`. The response JSON uses `shelfId`, not `shelf_id`.

With path, header or query bindings, Python passes the remaining body
members as separate arguments. Multiple members use one JSON object.
A single member goes on the wire **unwrapped**: for a string `sku`, send
`"w"`, not `{"sku":"w"}`. String payloads also accept UTF-8 `text/plain`.

Pass labels unencoded. Python clients reject `.` and `..` as complete
segments, including in upload keys. ASGI decodes `%2F` before routing;
use a greedy label for a value containing `/`.

If two flattened members like `proofValue` and `proof_value` map to the
same Python name, rename one in Smithy. Update references like `@signedBy`
but keep the wire header if needed. Modeled `request` and `services` keep
their keywords; FastAPI renames its injected arguments. `self` becomes
`self_`. If `auth` is taken, the auth context uses `auth_` with further
underscores as needed.

## Application wiring

For `WidgetApi`, open `src/generated/example/api/widget_api/`. The shared
`health_check_output.py` model lives one level above it. To check which
status, headers and body a result produces, read `operation_bindings.py`
and `api_response.py` in the service directory.

1. Implement the async methods in `apis/system_api_base.py` with the
   generated parameter names. Inject repositories and authorization
   checks into your implementation. `apis/system_api.py` dispatches to it.
2. Pass each implementation to `ApiServices` from `app_services.py`.
   From `app_factory.py`, use `create_app` for a new app or call
   `configure_services` once at startup to mount REST on an existing app.
3. Choose an exception policy. `create_app` takes a fallback handler;
   `configure_services` alone **doesn't** install one. On a host app call
   `configure_fallback_exception_handlers(app, handler)` or register your
   own handlers, including any [service errors](http/payloads.md#problem-details).

**Before exposing a server**, replace the default `handle_unexpected`
with a sanitized 500 response. `DefaultFallbackApiExceptionHandler` in
`api_exception_handler.py` includes traceback text in unexpected-error details.

For a local check using FastAPI's own handlers, save `app.py` outside
`src/generated/`:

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

For files, custom statuses or partial servers, see
[FastAPI routing](python-fastapi-routing.md). Register
[WebSocket handlers](http/websockets.md) separately.

### Authentication

Declare schemes on the service and order alternatives with `@auth`.
Operation-level `@auth` replaces that list. Use `@optionalAuth` to allow
missing credentials, **not** invalid ones, and `@auth([])` for a public
operation. Keep the bundled templates for protected operations.
[Wire a verifier and client credentials](http/authentication.md) or
[verify exact request bytes with `@signedBy`](http/authentication.md#signed-request-payloads).

## Generated client output

Import the registry and route clients from the service's **`client/`**
package, not the model namespace. Open and close your own transport.

| Python mode | Registry and factory | Group module | Transport |
| --- | --- | --- | --- |
| Async | `client_registry.create_api_clients` | `system_client.py` | `AsyncClient` |
| Sync | `sync_client_registry.create_sync_api_clients` | `system_sync_client.py` | `Client` |

With the generated `src/` on your import path, save `check_client.py`
beside `app.py` and run `python check_client.py`:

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

Expect `ok`. The server sends HTTP 200 with `{"status":"ok"}`. The client
returns `HealthCheckOutput`, not a raw response. If the generated modules
are missing, see [troubleshooting](troubleshooting.md).

Against a running server, drop the ASGI transport and pass the server URL
to the factory. For sync calls, use `with`, `Client`, `create_sync_api_clients`
and no `await`. For HTTPX2, use `httpx2` throughout. Don't mix clients,
transports, responses or exceptions from different libraries.

`client/operation_bindings.py` and `client/client_response.py` map statuses
to typed values. **Modeled errors can be return values.** Check the
[response and exception rules](python-client-bindings.md#handle-errors-at-the-call-site)
before using a result.

### TypeScript / fetch or axios

[Call the same route from TypeScript](typescript.md). Pass a custom Fetch
implementation or axios instance as the second argument to `createApiClients`.
The Fetch client binds native fetch to `globalThis` so `window.fetch` works
in Firefox. A pre-bound function keeps its receiver. Treat empty success
as `void`. For modeled errors, check [how each transport handles statuses](typescript.md#handle-errors-and-authentication).

## Python request validation

FastAPI checks labels, headers, queries, bodies and incoming WebSocket
messages before dispatch. Shared models and clients don't apply request-only
constraints when parsing responses.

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

For an operation taking `Order`, send `{"sku":"w"}`. Expect `quantity=1`
and `expedited=False`. Send `quantity` as `null`, `0`, `101` or, with
strict JSON validation, `"2"` and expect 422 without dispatch.

| Rule | What FastAPI checks |
| --- | --- |
| `@range`, `@length` | Inclusive bounds; either end may be absent. Length covers strings, blobs, lists and maps. A member's trait takes precedence over the same trait on its target. |
| `@pattern`, `@uniqueItems` | Python `re` supports lookarounds. Duplicate list values fail without reordering the list. |
| Nested values | Checks descend through structures, unions, list elements and map keys and values. Sparse body and frame lists retain nulls; repeated query values must be non-null. |
| Omission | Scalar, enum and empty collection defaults apply even to required members. Collections are fresh per instance or frame. The whole document can be absent when every field is optional or defaulted. Path labels stay mandatory. |
| Explicit null | Does not select a default. A defaulted body sent as null fails. A Python client can pass `None` to omit a defaulted body argument; the protocol sees the concrete value. |

[Server validation settings](configuration.md#http-settings) control JSON
coercion and unknown fields. Strict mode checks JSON primitives and
`intEnum`; headers, queries and labels still decode from text. Unknown
fields are ignored by default; `allow` retains them and `forbid` rejects
them. For policies on both sides see [Python model policies](python-model-policies.md).
The generated fallback `handle_validation_error` returns a generic 422
problem without echoing input. A custom handler gets the original exception.

## Split HTTP output

For independently installed Python clients and servers, generate separate
model and runtime distributions. This `settings.json` assumes one service,
`example.catalog#Catalog`, with all shapes in `example.catalog`.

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
   tree. Test each distribution separately: the client should import
   `example.catalog.catalog.client.client_registry`, the server
   `example.catalog.catalog.app_factory`.

For combined output, keep `bindings.py` and `request_validation.py` under
`smithplates/codegen/http/` with the models. The server uses
`body_validation.py`, `server_auth.py` and FastAPI; the client uses
`client_auth.py` and doesn't require FastAPI.

To generate a write-only server, use this **fragment — one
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

## Python model imports

When [migrating](rust-migration.md), [regenerate](regeneration.md) models,
runtime, servers and clients together in a clean tree. Don't overlay old
files: importing a stale `__path__.py` replaces the package search path
and can break later submodule imports.

Update direct imports for these Smithy shapes. For namespace `sample`
and the default import root:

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

Smithplates checks class names and file stems across the full projection
**before** applying output filters. It appends `_` until the new name is
free. If `Model__file__` already exists, import `Model__file___` from
`generated.sample.__file__`. If `model__path__.py` is taken, look for
`model__path___.py` and so on.

Smithy wire names, response lookup keys and SQL output don't change.
Run the [standalone type check](python-client-bindings.md#standalone-type-checking)
and import a nested package to catch stale modules.
