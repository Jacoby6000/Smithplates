# Python FastAPI routing

Use `@optionalRouteGroups` to choose REST routes at startup. Use
`@nativeResponses` to serve a file, stream or custom response from a handler.
You can use either trait without the other.

## Mount selected REST groups

1. [Import the trait models](rust-run.md#run-with-java-smithy) and enable the
   [FastAPI server](configuration.md#http-settings).
2. Tag the operations you want to mount together. Apply `@optionalRouteGroups`
   to the service, not to the operations.

**Fragment — Smithy model.** This version also enables native responses for
the next task. It uses the operations in the [routing example](../../templates/python/tests/http-fastapi-routing-api/smithy/smithy-files.smithy):
`Download` and `ReadStream` have the `files` tag; `Describe` has `catalog`.

```smithy
use smithplates.codegen.http#httpService
use smithplates.codegen.http#nativeResponses
use smithplates.codegen.http#optionalRouteGroups

@httpService
@optionalRouteGroups
@nativeResponses
service ResourcesApi {
    version: "1"
    operations: [Download, ReadStream, Describe]
}
```

3. [Regenerate](rust-run.md). Implement every method of the groups you
   want to expose. Look in `apis/files_api_base.py` for the `files` protocol.
4. Pass those implementations to `ApiServices` once at startup. Without
   `@optionalRouteGroups`, you must supply **every** group. With it, each
   missing implementation defaults to `None`.

**Fragment — application startup** for namespace `example` and Python import
root `generated`. Supply your `files` object, for example `Files()` below.

```python
from fastapi import FastAPI
from generated.example.resources_api.app_factory import configure_services
from generated.example.resources_api.app_services import ApiServices

app = FastAPI()
configure_services(app, ApiServices(files_api=files))
assert set(app.openapi()["paths"]) == {"/download", "/stream"}
```

`GET /metadata` now returns 404. The generated catalog code still exists;
neither the route nor its OpenAPI entry exists on this app. `ApiServices()`
mounts no groups. `create_app` uses the same selection and also installs
your [fallback exception handler](http-plugin.md#application-wiring).

To **omit files at generation time** instead, filter the
[output entry by tag](http-plugin.md#split-http-output). Register
[WebSockets](http-plugin.md#websockets) separately in either case.

## Return a native response

Apply `@nativeResponses` to your service and regenerate. The REST protocols
now accept a FastAPI `Response` in addition to each modeled result, including
JSON models. Choose the return type per call:

| Return from your method | Who sets the HTTP response? |
| --- | --- |
| Modeled result, such as `bytes` | Generated bindings choose the status, serialize the body and apply modeled headers. |
| `Response` or a subclass | You supply the status, headers and body. The router skips model validation and serialization and adds no static headers. |

**Fragment — application implementation.** For the service above, serve
`data/sample.bin` relative to the server's working directory. Include the
modeled `X-Default` header yourself.

```python
from fastapi.responses import FileResponse, StreamingResponse

class Files:
    async def download(self) -> FileResponse:
        return FileResponse(
            "data/sample.bin",
            filename="sample.bin",
            media_type="application/octet-stream",
            headers={"X-Default": "bound", "Cache-Control": "private"},
        )

    async def read_stream(self) -> StreamingResponse:
        return StreamingResponse(
            iter([b"first", b"second"]), media_type="application/octet-stream"
        )
```

Check with an HTTP client against your app. For a file containing
`0123456789`, `GET /download` with `Range: bytes=2-5` returns **206** and
`2345`. `GET /stream` returns **200** and `firstsecond`.

Returning a native response does **not** change the Smithy contract,
OpenAPI or generated clients. A client that expects only 200 for the
download can reject 206. Use a range-aware transport for that request.
