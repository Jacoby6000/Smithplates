# HTTP architecture

The Rust generator turns `@httpService` projections into Python FastAPI
servers, Python HTTPX or HTTPX2 clients, TypeScript fetch or axios clients,
and [Rust async reqwest clients](rust-http-client.md). See the
[HTTP guide](../usage/http-plugin.md) for the modeling rules.

## Pipeline

1. [Model discovery](../../rust/generator/src/model.rs) finds services and
   operations, including operations on nested resources.
2. [HTTP validation](../../rust/generator/src/http_validate.rs) checks the
   whole service. Target checks also consider which operations share an
   output. A tag filter cannot hide an invalid operation contract.
3. [The planner](../../rust/generator/src/planner.rs) selects services and
   tags per entry, follows model references and lowers the selection.
   Namespace filters restrict model emission. Keep the full projection
   available for type resolution across namespaces.
4. [Deck composition](../../rust/generator/src/deck.rs) adds the bundled
   models deck once across the server and client passes for an entry.
   `once` outputs belong to `runtime`; model bindings and `models/` paths
   belong to `models`. Other outputs follow their role. An override chain
   inherits its original output's target for filtering.

## HTTP IR

Start with the [trait definitions](../../rust/traits/models/) and
[contract checks](../../rust/generator/src/http_validate/) when changing
bindings. `bindings` checks labels, headers, queries, payloads and signatures;
`auth` resolves schemes and operation alternatives; `capabilities` rejects
combinations the selected target cannot implement. Renderers also read
projected shape traits directly. Cover both validation and generated behavior.

For `@httpPayload` with `@nestedProperties`, send the payload target on
the wire. Reconstruct the outer input for service dispatch. Keep request
and response bindings distinct when an operation reuses a shape.

## Python operation bindings

[`py_bindings`](../../rust/generator/src/py_bindings.rs) groups operations by
ordered authentication alternatives and anonymous access, and separately by
response variants. Preserve both Python and Smithy lookup keys. Include
service errors in client dispatch. Keep client imports independent of FastAPI.

- **WebSockets:** authenticate the handshake before `accept()`, outside the
  message loop. Check required, optional and public operations with telemetry
  enabled. Keep socket operations out of REST route groups.
- **Signed payloads:** authenticate, read bounded bytes, verify, then decode
  and validate. Verify an omitted body as zero bytes before applying defaults.
  Preserve empty `text/plain` values. Check nested numbers, strings and keys
  before serialization. Sign and send the same bytes. Never inspect buffered
  content on an unread stream, including in telemetry code.
- **Request validation:** keep defaults on shared models and constraints on
  request types and route bindings. Preserve member overrides, JSON aliases,
  explicit nulls and omitted fields. Validate mixed body members together
  before dispatch. Keep `request_validation.py` usable without FastAPI.
- **Naming:** reserve route parameters before choosing framework imports and
  helper names. Use the same Python attribute for declaration, header lookup
  and body exclusion. Serialize by wire alias. Test both directions when a
  Smithy member name differs from its JSON key.

See [FastAPI routing](../usage/python-fastapi-routing.md),
[model policies](../usage/python-model-policies.md) and
[client bindings](../usage/python-client-bindings.md) for the public options.

### Signed JSON regression cases

- In [the FastAPI decoder](../../rust/generator/templates/fastapi/app_services.py),
  check UTF-8 in decimal-mode object pairs before a duplicate key overwrites
  an earlier value. Include root strings, arrays and escaped lone surrogates.
- In [the client serializer](../../rust/generator/templates/httpx/client_response.txt),
  reject non-finite numbers and invalid keys before JSON encoding can change
  them. Check extra fields separately from declared fields. A list or map
  edited in place can remain absent from Pydantic's `model_fields_set`.
  Preserve populated defaults when serializing with `exclude_unset=True`.
- Forward a request model through a client before its deferred serializer
  has been built. Check the exact signed bytes for omitted values, aliases,
  explicit nulls and extras.

## HTTP transforms

[`openapi::transform`](../../rust/generator/src/openapi.rs) fills missing
HTTP errors and REST JSON protocol traits, then strips selected codegen
traits from a copy. `smithplates --openapi` writes that copy as `model.json`.
Run the OpenAPI plugin in a second build: sibling plugins in the original
build still receive the original projection. See [OpenAPI staging](rust-openapi.md).

## HTTP renderer

The Rust modules below build views for [bundled templates](../../rust/generator/templates/).
The [language decks](../../templates/) select files, variants and output paths.

### Change map

| Change | Rust source | Fixture to start with |
| --- | --- | --- |
| FastAPI route registration or dispatch | [fastapi](../../rust/generator/src/fastapi/) | `python/http-fastapi-routing-api` |
| Shared models and request validation | [py_models](../../rust/generator/src/py_models.rs) | `python/http-fastapi-httpx-combined-api` |
| Auth and response tables | [py_bindings](../../rust/generator/src/py_bindings/) | `python/http-fastapi-auth-api` |
| Python payloads and transport | [httpx](../../rust/generator/src/httpx/) | `python/http-fastapi-httpx-payloads-api` |
| WebSocket labels and handlers | `fastapi/websocket.rs`, `httpx/websocket.rs` | `python/http-fastapi-websocket-path-params-api` |
| TypeScript clients and models | [ts_client](../../rust/generator/src/ts_client/), [ts_models](../../rust/generator/src/ts_models.rs) | `typescript/http-fetch-auth-client-api`, `typescript/http-axios-combined-api` |
| Rust JSON client | [reqwest](../../rust/generator/src/reqwest/) | `rust/http-json-client-api` |

## Test coverage

Add rejection cases to [HTTP validation tests](../../rust/generator/src/http_validate/tests.rs).
Compare [golden output](testing.md#golden-render-tests) and run the affected
[language harness](integration-tests.md). For OpenAPI changes, compare a fresh
Petstore export with the reference document.

See the [v0.12.1 HTTP architecture](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/http-architecture.md)
for the previous plugin.
