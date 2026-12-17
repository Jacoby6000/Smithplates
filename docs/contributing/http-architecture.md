# HTTP architecture

The HTTP pipeline turns Smithy `@httpService` models into generated server and client artifacts via the language-neutral planner (`outputs.json` + `CodegenPlanner`) and Scalate SSP templates.

## Pipeline

```text
Smithy model
  -> HTTP problem transform
  -> HTTP service IR + HttpCoreModelExtractor (neutral ModelSet)
  -> CodegenPlanner (bundled + optional consumer decks)
  -> Scalate SSP templates (TemplateView + HttpNeutral* attributes)
  -> generated FastAPI / httpx / TypeScript / WebSocket artifacts
```

The plugin extracts `HttpServiceIr` once. After target prevalidation, the renderer lazily converts and validates that IR through `HttpCoreModelExtractor`, sharing the result across output entries.

## Python operation bindings

Group operations by ordered authentication alternatives and anonymous access, and separately by complete response variants. Include service errors in client variants. Emit each group once per service and target, with both Python and Smithy lookup keys. Keep shared values immutable: route code can replace one table entry without changing another.

The models deck emits the response helpers. Client and server decks emit separate authentication helpers so client imports do not require FastAPI.

`HttpServiceOutputEntry.select` routes existing bindings before planning. `once` belongs to `runtime`; model bindings and deck-relative `models/` templates belong to `models`; other outputs follow the client or server pass. Route each override chain by its root and leave resolution to the planner. Keep qualified paths for rendering. Tag filters narrow operations before service and route-group expansion. Follow their model references before restricting emitted namespaces. Resolve types and compute request validation against the complete model so shared definitions stay identical across roots.

Python WebSocket handshakes use the operation auth tables, including inherited
and optional bearer auth. `HTTPConnection` lets the verifier share credential
extraction across requests and WebSockets. Keep verification before `accept()`
and outside the message loop, including in the telemetry branch. Resolve client
credentials and check redirect safety before opening either transport.
Gate unsupported targets, scheme combinations and ambiguous Python binding
keys in `validateHttpCapabilities`; never drop alternatives.
The path-label golden covers plain sockets. The Python OpenTelemetry loopback
harness exercises required, optional and public operations together.

## HTTP IR

`smithplates-http-ir` owns:

- Smithplates HTTP trait IDL (`@httpService`, `@httpProblem`, `@httpStaticHeader`, `@websocket`, `@signedBy`);
- HTTP service extraction and body-binding resolution (including `@nestedProperties` → `NestedDocument`);
- route grouping from Smithy `@tags`;
- model transforms for OpenAPI compatibility;
- `HttpCoreModelExtractor` / `HttpCoreMetaBuilder` for neutral core metadata.

Start here when changing how Smithy HTTP models are interpreted.

`HttpPayloadExtractor` resolves explicit payloads, media types and streaming
traits independently of the rendered type name. It validates `@signedBy`
against sibling bindings before lowering. Keep signatures out of automatic
body parsing: authenticate, read bounded bytes, verify, then validate with the
same request types used by ordinary routes. For omitted signed JSON, validate
the default from `wireBindings` only after verifying zero bytes. `memberDefault`
rejects unsupported non-null signed defaults after resolving aliases. Reject
a decoded `None` before dispatch without reparsing the JSON. Decode
`text/plain` strings literally, even when empty. Signed OpenAPI request schemas
keep their recursive definitions under the operation's JSON body schema.
Exclude null only at the root for `Document` and its aliases.
An operation-specific JSON Schema `$id` scopes `$defs` references independently
of router prefixes.
The decimal decoder accepts escaped unpaired surrogates. Check every decoded
string and key for valid UTF-8 as object pairs are decoded, before duplicate
keys overwrite earlier values. Check root strings and arrays after decoding.
Check nested numbers and UTF-8 strings (including keys and extras) before
`signed_json_bytes` serializes the body. Serialization can replace lone
surrogates in keys and turn non-finite floats into JSON null. The client signs that one
serialization and sends it as content. Pass signed
requests' query values as raw pairs so client defaults cannot replace them.
For signed and binary operations, check modeled request headers and effective
auth bindings before generating clients that replace trace context headers.
Reject dot segments in the shared path label encoder. Scope flattened parameter
aliases to each operation across the client, protocol and route.
Use `FrameworkNames` for injected FastAPI arguments and all references,
including authentication and tracing on routes without a request body.
Never access buffered content for an unread stream,
including in telemetry. Exercise both transports with the Python payload
golden and `language-test-harnesses/python-otel/run-tests.sh`.

Python templates read effective service and field traits for
[route registration](../usage/python-fastapi-routing.md) and
[model validation](../usage/python-model-policies.md). `PythonClientBindings`
resolves [wire options](../usage/python-client-bindings.md) shared by both
client modes. Register new trait resources in the HTTP IR manifest and
`HttpTestModelLoader`. Strip codegen-only traits in the HTTP transformer.

`HttpRequestValidation` walks FastAPI inputs in the Smithy model before rendering.
It retains traits on inline collections and gives member traits precedence over target traits.
The Python templates generate request subclasses for document bodies and nested
objects. Mixed bindings validate multiple body members in one payload-only model
before passing individual arguments to the service. Reuse the payload field map
for declarations and dispatch; `Field` aliases carry the original JSON keys.
Use `structureAttribute` with all structure member names for model declarations
and server response headers. Lookup and JSON exclusion need the same attribute;
client bindings need the Smithy member name for validation.
Reserve route parameter names before choosing local helpers. Use `FrameworkNames`
for Python imports, primitive annotations and validators. Use its `request` map
for both imports and references, including union target aliases. Pass `by_alias=True`
at wire serialization sites for Pydantic 2.10 compatibility. Both HTTP clients share
the member body adapter in `client_response.py`. WebSocket labels decode for
validation but handlers receive the original text. Keep defaults on shared models
and constraints on request types and route bindings. Use `validationArgs` for
payloads: adding `strict=True` to string bodies blocks decoding `text/plain` bytes.
The server deck emits
`request_validation.py` once for list uniqueness, strict integer enums and nested
request schemas. Keep this module Pydantic-only: combined clients import it
through shared models. Defer request subclass schemas so client imports
never compile server patterns. Resolve `@modelPolicy` once per owning shape
when building request rules. Carry scalar strictness through lists and maps;
read the nested shape's own policy at each structure or union. Mixed REST
bodies and WebSocket member frames use the input shape's unknown-field policy.
Signed request subclasses with allowed extras
use the `Document` validator on each extra value. When an extra matches a
Python field name, check the original mapping for the wire alias before
counting the field as set. Check extras separately from collection defaults.
Build deferred serializers
when forwarding these models through signed clients. In-place edits to default
lists and maps leave `model_fields_set` unchanged. During finite-number checks,
copy only changed paths to mark populated defaults as set. Serialize once with
`exclude_unset` to retain explicit nulls and extras without adding absent fields.
FastAPI routes import the JSON null guard from
`body_validation.py`. Raise `RequestValidationError` for explicit null so
fallback handlers and telemetry recognize validation failures. Keep invariant list and dict annotations
identical to the shared model via `requestOverride`, including flattened parameters
and WebSocket message members. Use `requestExport` for declarations, imports
and recursive references, including collections. Response lookup checks the
registered name before the generated subclass's `__smithplates_response_type__`.
Put FastAPI bindings
and validators in `Annotated` so the framework retains both.
Use `wireBindings` for REST and WebSocket client presence: only defaults rendered by `memberDefault`
permit omission of required members, excluding path labels. Use `wireType`
for text bindings across routes, protocols and clients. Serialize member bodies with the same
JSON adapter for scalar, structure and collection values.
Use `websocketMemberType` for both member-message dictionaries. It combines JSON aliases and server defaults in one `Field` without changing the constrained type.
Resolve JSON keys with `jsonMemberName` for shared models, mixed bodies, nested payload wrappers, and client response header values. Server header extraction uses Python attributes. Repeat aliases on request overrides because a new field declaration replaces the inherited metadata.
Use `annotatedMemberType` for union aliases and WebSocket members. Assigning `Field` to a union tag like `str` shadows its type during annotation evaluation.
Use `targetView` for structure imports, annotations and enum defaults so field assignments cannot shadow imported types.
Test both directions with `http-fastapi-httpx-combined-api` and `http-fastapi-websocket-api`.

Typical changes:

- Add or change an HTTP codegen trait.
- Change route-group extraction from Smithy `@tags`.
- Change request/response binding interpretation (payload, nested properties, headers).
- Change warning or validation behavior around problem details or WebSockets.

## HTTP transforms

Smithplates ships transforms for compatibility with standard Smithy tools:

- `applyHttpProblemHttpError`
- `applyHttpServiceRestJson1`
- `stripSmithplatesHttpCodegenTraits`

The build plugin applies the HTTP problem transform before extraction. Consumer OpenAPI projections can use the same transform names in `smithy-build.json`.

Transform changes should be tested both as direct model transforms and through OpenAPI-oriented fixtures when they affect exported Smithy models.

## HTTP renderer

`smithplates-http-service-renderer` owns:

- HTTP codegen settings and deck composition;
- FastAPI server artifact selection;
- Python httpx and TypeScript axios/fetch client artifact selection;
- neutral template attribute builders (`HttpNeutralModelTemplateAttributes`, `HttpNeutralServiceTemplateAttributes`, `HttpNeutralRouteGroupTemplateAttributes`);
- bundled HTTP server and client template precompilation.

Bundled templates currently target:

- Python/FastAPI servers (REST + `@websocket`);
- Python/HTTPX and HTTPX2 clients;
- TypeScript clients (`fetch` or `axios`).

Typical changes:

- Add generated route, protocol, response, model, client, or exception attributes.
- Change FastAPI app wiring or WebSocket router emission.
- Change problem+json exception output.
- Add golden coverage for another framework or language variant.

## Plugin orchestration

`smithplates-plugin` wires `smithplates.<language>.http` settings to the HTTP pipeline:

- validates HTTP language targets;
- extracts HTTP IR;
- logs extraction warnings;
- plans and renders configured language targets from `outputs.json` decks;
- writes generated artifacts through Smithy's file manifest.

## Test coverage

HTTP golden cases live under:

- `templates/python/tests/http-fastapi-*`, `http-httpx-*`, websocket and nested-properties cases;
- `templates/typescript/tests/http-axios-*`, `http-fetch-*` (including websocket).

They are exercised by `CodegenTemplateTestSuite`. Example-level HTTP behavior is covered by the Python petstore, TypeScript petstore client, and shared example tests under `example/tests/`.

## Change map

| Goal | Primary modules | Tests to start with |
|------|-----------------|---------------------|
| Add or change an HTTP trait | `smithplates-http-ir` | HTTP IR tests, HTTP golden case |
| Change OpenAPI compatibility transforms | `smithplates-http-ir` transforms | transform tests, OpenAPI projection example |
| Change generated FastAPI output | `smithplates-http-service-renderer`, `templates/python/src/http/server` | HTTP golden case, example HTTP tests |
| Change generated Python HTTP client output | `smithplates-http-service-renderer`, `templates/python/src/http/client` | HTTP client golden case |
| Change generated TypeScript client output | `smithplates-http-service-renderer`, `templates/typescript/src/http` | TypeScript golden cases, example/typescript |
| Change HTTP plugin settings | `smithplates-plugin` HTTP settings | plugin settings specs, HTTP golden case |
| Add another HTTP framework | HTTP renderer deck composition, templates, validators | new golden variant and example coverage |

HTTP codegen should keep generated route modules thin. Business behavior belongs behind generated protocol boundaries in hand-written application code.
