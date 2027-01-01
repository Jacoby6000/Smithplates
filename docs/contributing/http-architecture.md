# Trace an HTTP change

If the wrong operations appear, start with [selection](#pipeline). If the
right operation sends the wrong bytes, follow its [binding](#http-ir) into
the [renderer](#change-map). For supported modeling choices, see the
[HTTP guide](../usage/http-plugin.md).

## Change map

Pass the fixture key in the last column to
[`run-template-golden-tests.sh`](testing.md#golden-render-tests).

| Change | Source | First fixture |
| --- | --- | --- |
| Resource operations and grouping | [model.rs](https://github.com/Smithplates/smithplates-codegen-core/blob/main/src/model.rs) | `python/http-fastapi-resource-nested-api` |
| FastAPI dispatch or route order | [routes.rs](https://github.com/Smithplates/smithplates-http-python/blob/main/src/fastapi/routes.rs) | `python/http-fastapi-routing-api` |
| Shared models and request validation | [py_models](https://github.com/Smithplates/smithplates-http-python/blob/main/src/py_models.rs), [validation.rs](https://github.com/Smithplates/smithplates-http-python/blob/main/src/fastapi/validation.rs) | `python/http-fastapi-httpx-combined-api` |
| Auth alternatives and response tables | [py_bindings](https://github.com/Smithplates/smithplates-http-python/tree/main/src/py_bindings) | `python/http-fastapi-auth-api`, `python/http-fastapi-service-errors-api` |
| HTTPX or HTTPX2 payloads | [httpx](https://github.com/Smithplates/smithplates-http-python/blob/main/src/httpx.rs) | `python/http-fastapi-httpx-payloads-api`, `python/http-httpx2-client-api` |
| WebSocket labels and handshake | [FastAPI](https://github.com/Smithplates/smithplates-http-python/blob/main/src/fastapi/websocket.rs), [Python client](https://github.com/Smithplates/smithplates-http-python/blob/main/src/httpx/websocket.rs) | `python/http-fastapi-websocket-path-params-api` |
| TypeScript transport and models | [ts_client](https://github.com/Smithplates/smithplates-http-typescript/tree/main/src/ts_client), [ts_models](https://github.com/Smithplates/smithplates-http-typescript/blob/main/src/ts_models.rs) | `typescript/http-fetch-auth-client-api`, `typescript/http-axios-combined-api` |
| Rust clients and GET bindings | [Rust provider and tests](rust-http-client.md) | `rust/http-json-client-api` for reqwest; [provider tests](rust-http-client.md#tests) for GETs |

## Pipeline

1. [`model::services`](https://github.com/Smithplates/smithplates-http-core/blob/main/src/model.rs)
   walks direct operations, resource lifecycle methods,
   collection operations and nested resources. An `@httpService` operation
   needs `@http` and a tag. Only its **first** tag controls grouping.
2. [HTTP validation](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate.rs) checks the
   whole service. A tag filter cannot hide a malformed operation. Target
   checks also consider which operations share an output, including
   models-only and runtime-only selections.
3. [HTTP planning](https://github.com/Smithplates/smithplates-http-core/blob/main/src/planner.rs) intersects services and
   tags, then follows inputs, outputs, service errors and operation errors.
   Namespace selection limits emitted models, not type resolution. An
   unmatched tag must not leave a runtime helper behind.
4. [HTTP deck composition](https://github.com/Smithplates/smithplates-http-core/blob/main/src/deck.rs)
   adds bundled models once per entry across the server and client passes.
   Rust request bindings and ureq skip the model deck. `once` belongs to
   `runtime`; model bindings and other `models/` templates belong to
   `models`. Other files follow their role. Overrides inherit the original
   target. Check combined and split output with [split.rs](../../rust/generator/tests/split.rs).

## HTTP IR

[`http_validate::plan`](https://github.com/Smithplates/smithplates-http-core/blob/main/docs/operations.md)
returns ordered warnings, the source-protection flag and checked operations.
Look up each operation by **service and operation ID**. Reused operations
can inherit different auth and errors. Reused input shapes can bind labels
in different positions or with different greediness. Preserve wire names,
defaults and payload kinds. Apply target naming and encoding in the renderer.

- [Binding checks](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate/bindings.rs) cover
  labels, queries, headers, payloads and signatures. For `@httpPayload`
  with `@nestedProperties`, send the payload target, not the outer input.
  Reconstruct the input for dispatch. Test both directions for reused shapes.
- [Auth](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate/auth.rs) resolves service
  schemes and operation alternatives. [Capability checks](https://github.com/Smithplates/smithplates-http-core/blob/main/src/http_validate/capabilities.rs)
  reject combinations a target cannot implement.
- WebSockets use the HTTP URI and tag but not the REST handler. Authenticate
  the handshake before `accept()`, outside the message loop. Exercise
  required, optional and public operations with telemetry enabled.

## Python operation bindings

[`py_bindings`](https://github.com/Smithplates/smithplates-http-python/blob/main/src/py_bindings.rs) groups operations
by ordered auth alternatives and anonymous access, separately from response
variants. Keep Python and Smithy lookup keys. Include service errors in
client dispatch. Client imports must work without FastAPI.
See the public [routing](../usage/python-fastapi-routing.md),
[model policy](../usage/python-model-policies.md) and
[client binding](../usage/python-client-bindings.md) contracts.

### Responses and imports

Share a typed client binding only when the success variant (including
headers), blob handling, extra 204 and ordered error IDs agree.
[Response construction](https://github.com/Smithplates/smithplates-http-python/blob/main/src/httpx.rs) reuses
`py_bindings::response::success`. Distinct bindings can share an ordered
multi-error alias and validator map, but each keeps its own status lookup.
Emit `error_sets` before `binding.annotation` or `binding.mapping` in an
edited response page. `binding.validators` retains response order.

Keep each validator compatible with the method return type under strict
mypy. The transport handles streaming iterators separately. Use one validator
mapping per model for typed and dynamic parsing. Client response keys use
the Smithy name, except a model named `__empty__` uses its full ID so it
cannot collide with an empty success.

The Python provider's [`python_strategy`](https://github.com/Smithplates/smithplates-http-python/blob/main/src/lib.rs) reserves
classes and modules across the projection **before** filtering services.
Use `class` for model annotations and imports, `base_class` for non-models
and `file` for both filenames and imports. Test `__name__`, `__file__` and
`__path__` with a filtered client. SQL naming must not change.

### Requests and signatures

Keep defaults on shared models and request constraints on route bindings
and request types. Reserve route parameters before naming helpers. Use the
same attribute for declaration, header lookup and body exclusion; serialize
by wire alias. Validate mixed body members together before dispatch. Keep
`request_validation.py` independent of FastAPI.

For signed requests, authenticate, read bounded bytes, verify, then decode
and validate. Sign and send the same bytes. Verify an omitted body as zero
bytes before applying defaults. Preserve empty `text/plain` values. Never
read buffered content from an unread stream, including in telemetry.

### Signed JSON regression cases

- Check UTF-8 in the [FastAPI decoder](https://github.com/Smithplates/smithplates-http-python/blob/main/templates/fastapi/app_services.py)
  before a duplicate key can overwrite an invalid decimal-mode object pair.
  Cover root strings, arrays and escaped lone surrogates.
- In the [client serializer](https://github.com/Smithplates/smithplates-http-python/blob/main/templates/httpx/client_response.txt),
  reject non-finite numbers and invalid nested keys before encoding. Check
  extras separately. In-place list or map edits can leave a populated default
  out of `model_fields_set`; preserve it with `exclude_unset=True`.
- [Forward a request](../../templates/python/tests/http-fastapi-httpx-payloads-api/test_payloads.py)
  before Pydantic builds its deferred serializer. Compare exact signed bytes
  for aliases, omission, explicit nulls, member overrides and extras.

## Test coverage

Run `cargo test --workspace --locked` in HTTP core for binding changes
and in each affected [language repository](architecture.md#provider-boundaries)
for renderer changes. In the aggregate, run from `rust/`:

```bash
cargo test --locked -p smithplates --test split
cargo test --locked -p smithplates --test embedding
cargo test --locked -p smithplates --test protected
```

For Python transport or import changes, use Java Smithy 1.71.0 and `uv`
with the [host setup](rust-generator.md#host-checks). From `rust/`:

```bash
cargo test --locked -p smithplates --test cli java_query_timestamps_reach_httpx -- --ignored
```

This checks strict typing and sync/async mock requests for both HTTPX
libraries, including repeated timestamp queries, errors, binary and streaming
responses. It also checks [module names](../../rust/generator/tests/module_names.py)
and [both import orders](../../rust/generator/tests/paths.py). Keep its
[validated model](../../rust/generator/tests/query_timestamps.smithy) separate
from the pinned mixed-input case, whose outer `@timestampFormat` fails
Smithy validation. Finish with the affected [language harness](integration-tests.md).

## HTTP transforms

For export-only changes, test [`openapi::transform`](https://github.com/Smithplates/smithplates-http-core/blob/main/src/openapi.rs),
not a client deck. It fills missing HTTP statuses and REST JSON protocol
traits and strips selected codegen traits from a copy. Run the
[second Smithy build](rust-openapi.md) and compare the Petstore document.
