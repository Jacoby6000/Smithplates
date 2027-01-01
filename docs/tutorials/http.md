# Call a generated FastAPI route with HTTPX

Check the status and JSON from `GET /health`, then call the same route
with a generated client. Both requests run in one process without opening
a port. Expect `GET /health: 200 ok`.

Complete the [project setup](../usage/getting-started.md) first. Stay in
`widget-demo/` beside `smithy-build.json` with `.venv` active. You'll create
three files: `settings.json`, `model/api.smithy` and `check_http.py`.

## Configure HTTP generation

Install the server and client libraries:

```sh
python -m pip install fastapi==0.141.1 httpx==0.29.0
```

Save **`settings.json`**. The server and client share the `generated`
package under `src/` in the build output.

```json
{
  "python": {
    "http": {
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx" },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

## Author an HTTP model

Save **`model/api.smithy`**. `@httpService` selects the service, `@http`
assigns the route and `@tags(["system"])` puts the operation in the
`system` route group.

```smithy
$version: "2.0"

namespace example.api

use smithplates.codegen.http#httpService
use smithy.api#http
use smithy.api#readonly
use smithy.api#tags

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

## Run `smithy build`

```sh
smithy build --projection source --plugin smithplates
find build/smithy/source/smithplates -type f
```

Smithy can report `0 artifacts` because the CLI writes the files.
Check that the build succeeded and the listing includes:

```text
build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_factory.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_services.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api_base.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/client/system_client.py
```

## Check the route and client

Save **`check_http.py`**. The generated route calls your `SystemApi`
implementation. `ASGITransport` sends requests straight to the FastAPI
app. `SystemApiClient` supplies the method and URL path for the second
request and returns a `HealthCheckOutput` model.

```python
import asyncio

import httpx
from fastapi import FastAPI
from generated.example.api.health_check_output import HealthCheckOutput
from generated.example.api.widget_api.apis.system_api_base import SystemApiServiceProtocol
from generated.example.api.widget_api.app_factory import configure_services
from generated.example.api.widget_api.app_services import ApiServices
from generated.example.api.widget_api.client.system_client import SystemApiClient


class SystemApi(SystemApiServiceProtocol):
    async def health_check(self) -> HealthCheckOutput:
        return HealthCheckOutput(status="ok")


async def main() -> None:
    app = FastAPI()
    configure_services(app, ApiServices(system_api=SystemApi()))
    transport = httpx.ASGITransport(app=app)
    base_url = "http://test"
    async with httpx.AsyncClient(transport=transport, base_url=base_url) as client:
        response = await client.get("/health")
        assert response.status_code == 200
        assert response.json() == {"status": "ok"}

        system = SystemApiClient(client, base_url=base_url)
        result = await system.health_check()
        assert result.model_dump() == response.json()
        print("GET /health:", response.status_code, result.status)


asyncio.run(main())
```

Put the **parent** of `generated/` on the Python import path:

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_http.py
```

Expected output:

```text
GET /health: 200 ok
```

For `No module named 'generated'`, run the command from `widget-demo/`
and check the `src/generated/` paths in the [build listing](#run-smithy-build).

## Change the response or route

- **Behavior:** change `"ok"` in `SystemApi` and the JSON assertion in
  `check_http.py`. Rerun the Python command. No rebuild needed.
- **URL:** change `uri` in `model/api.smithy`, [regenerate](../usage/regeneration.md)
  and update the raw GET and printed path in `check_http.py`. The generated
  client now uses the new path without a change to `system.health_check()`.

To [generate a TypeScript client](../usage/typescript.md), restore `/health`
in `model/api.smithy` first. The TypeScript test server expects that path.
You can also [add a Python module listing the operations](../usage/custom-templates.md#http-variant-add-a-python-module).
