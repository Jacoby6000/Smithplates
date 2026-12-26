# Python FastAPI routing

Set `python.http.server.webFramework` to `fastapi` in
[`settings.json`](http-plugin.md#configuration). [Import the trait models](rust-run.md#run-with-java-smithy)
and apply either service trait independently or combine them:

```smithy
use smithplates.codegen.http#httpService
use smithplates.codegen.http#nativeResponses
use smithplates.codegen.http#optionalRouteGroups

@httpService
@optionalRouteGroups
@nativeResponses
service ResourcesApi {
    version: "1"
    operations: [Download, Describe]
}
```

## Mount selected REST groups

By default, `ApiServices` requires an implementation for every route group.
With `@optionalRouteGroups`, each field defaults to `None`. `configure_services`
and `create_app` mount only groups with an implementation. For operations
tagged `files` and `catalog`, this app exposes only `files`:

```python
from fastapi import FastAPI
from generated.example.resources_api.app_factory import configure_services
from generated.example.resources_api.app_services import ApiServices

app = FastAPI()
configure_services(app, ApiServices(files_api=files))
```

Omitted routes are absent from OpenAPI. `ApiServices()` mounts no REST
groups. Configure each app once at startup. WebSocket registration is separate.

## Return a native response

With `@nativeResponses`, every REST service method may return a FastAPI
`Response` subclass alongside its modeled return type. For example, a
buffered blob operation can serve a file directly:

```python
from fastapi import Response
from fastapi.responses import FileResponse

class Files:
    async def download(self) -> bytes | Response:
        return FileResponse(
            "data/sample.bin",
            filename="sample.bin",
            headers={"Cache-Control": "private"},
        )
```

The server returns the response unchanged. `FileResponse` handles byte
ranges; `StreamingResponse` can stream an iterator. This also works for
operations with a JSON model output. The handler owns the status, headers
and body, including any required static headers. Native responses bypass
model validation and serialization. Ordinary results still use generated
bindings. OpenAPI and generated clients follow the Smithy contract.
