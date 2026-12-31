# Bind HTTP payloads and problem details

Use `@httpPayload` when one member supplies the body. Use `@httpProblem`
when an error needs an RFC 9457 response. Start with the
[HTTP service and bindings](../http-plugin.md#bind-path-query-headers-and-body).
For each fragment, put `use` statements before your shapes, reference the
shapes from your operation or service and regenerate.

## Nested payload bodies

To send a structure at the JSON root but keep the outer operation input
in your Python service protocol, add `@nestedProperties` to the sole
payload member.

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
the payload remains the wire body but Python dispatches separate arguments.
An optional nested payload accepts omission or JSON `null` as `None`.
For bare JSON responses, see [Python client bindings](../python-client-bindings.md#json-responses-and-empty-success).

## Binary and streaming payloads

For raw bytes, bind a blob with `@httpPayload`. Rust supports a required, non-streaming blob
**response** only for [specific GETs](../rust-http-client.md#get-payloads).

**TypeScript:** Both [Fetch and axios](../typescript.md) reject blob
payloads. For responses, `@httpPayload` requires a success body targeting
a `structure` or `union` without dynamic headers. Use document fields on
modeled errors. Within each operation, success and each modeled error
must have distinct HTTP status codes.

**Python:** Set `@mediaType` on the blob or use the default `application/octet-stream`.
Even `@mediaType("application/json")` preserves bytes and whitespace.
Python supports static response headers, including a `Content-Type`
override, but not dynamic header members alongside a blob response.

| Task | What to pass or check |
| --- | --- |
| Limit buffered inputs | FastAPI limits signed and buffered blob requests to **1 MiB** by default. Pass nonnegative `max_body_bytes=` to `configure_services` or `create_app`. Excess returns 413. |
| Verify raw bytes without parsing | Apply [`@signedBy`](authentication.md#signed-request-payloads) to a required, buffered input blob. |
| Omit an optional blob | Pass `None`. The client omits the body and removes `Content-Type` even with a client default. FastAPI treats an empty untyped body as `None`. |
| Send zero bytes deliberately | Pass `b""`. The request includes `Content-Type`; the blob still has to meet `@length`. |
| Send a file part instead of raw bytes | Use [multipart binding](../python-client-bindings.md#multipart-file-upload) on the Python client. |

### Reserved headers and queries

For signed or binary operations, bind queries with `@httpQuery`, not URI
literals. Explicit values [override client query defaults](../python-client-bindings.md#repeated-timestamp-queries).
For signed or raw blob inputs, leave `Content-Type`, `Content-Length` and
`Transfer-Encoding` to the transport, even for optional blobs. Don't bind
them via input members or active auth. With [client tracing](../python-opentelemetry.md),
`traceparent` and `tracestate` are also reserved on signed or binary
operations, including for proofs and API keys. This restriction doesn't
affect query keys or metrics-only clients.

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

FastAPI handlers consume and return async byte iterables. The buffered
limit doesn't apply. For `@length`, the server checks the maximum before
yielding each request chunk and the minimum at EOF. Consume the stream
fully to check the minimum.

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

Read inside the context manager so early exit closes the response. For
sync methods, use ordinary iterables, `with` and `for`. For operations
with modeled errors, [check the returned type](../python-client-bindings.md#handle-errors-at-the-call-site)
before iterating. For a round-trip test, compare the downloaded bytes
with the original archive, not the number or size of chunks.

## Problem details

Declare an error in `operation.errors` if one method can return it, or
`service.errors` if it applies across the service. Give the structure
`@error("client")` or `@error("server")` and a status. Use `@httpError`
for ordinary JSON or `@httpProblem` for [RFC 9457](https://datatracker.ietf.org/doc/html/rfc9457).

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
| Operation | Return the error model in the protocol's result union, for example `return WidgetNotFound(detail="No such widget")`. The binding picks 404. Don't raise a Pydantic model. |
| Service | Import `WidgetNotFoundApiError` from the service's `api_exceptions` and `raise WidgetNotFoundApiError(instance="/requests/42")`. Install the [fallback handlers](../http-plugin.md#application-wiring). You can override `detail` per occurrence. |

For the service example, check for **404** with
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

The shared `HttpProblem` base lives under `smithplates/codegen/http/` as
`http_problem.py` or `httpProblem.ts`. An unrelated `Problem` model in
your namespace doesn't conflict. Python and TypeScript response parsers
return modeled error values; Rust reqwest uses [typed error variants](../rust-http-client.md#responses-and-diagnostics).
