# HTTP quickstart

Generate a FastAPI route and an HTTPX client, then test `GET /health`
in the same Python process. No server needs to be running.

Start with the [shared setup](../usage/getting-started.md). Run the commands
beside `smithy-build.json` with `.venv` active.

## Configure HTTP generation

Install FastAPI, HTTPX for the generated client and HTTPX2 for `TestClient`:

```sh
python -m pip install fastapi==0.141.1 httpx==0.29.0 httpx2==2.9.1
```

Save `settings.json` ([inline for Scala 0.12.1](scala.md#1-use-the-released-plugin)).
`sourceOutputDir` puts the Python package `generated` under `src/`.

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

Save `model/api.smithy`. `@httpService` selects the service, `@http`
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

Smithy can report zero artifacts when an external command writes the files.
Check that the build succeeded and the listing includes these files:

```text
build/smithy/source/smithplates/src/generated/example/api/health_check_output.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_factory.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/app_services.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/apis/system_api_base.py
build/smithy/source/smithplates/src/generated/example/api/widget_api/client/system_client.py
```

## Minimal HTTP wiring (Python)

Save `check_http.py` beside `smithy-build.json`. The generated route in
`system_api.py` calls your `health_check` method. Implement the protocol
from `system_api_base.py` and pass the instance to `configure_services`.

```python
from fastapi import FastAPI
from fastapi.testclient import TestClient
from generated.example.api.health_check_output import HealthCheckOutput
from generated.example.api.widget_api.apis.system_api_base import SystemApiServiceProtocol
from generated.example.api.widget_api.app_factory import configure_services
from generated.example.api.widget_api.app_services import ApiServices


class SystemApi(SystemApiServiceProtocol):
    async def health_check(self) -> HealthCheckOutput:
        return HealthCheckOutput(status="ok")


app = FastAPI()
configure_services(app, ApiServices(system_api=SystemApi()))

with TestClient(app) as client:
    response = client.get("/health")
    assert response.status_code == 200
    assert response.json() == {"status": "ok"}
    print("GET /health:", response.status_code, response.json()["status"])
```

Put the **parent** of `generated/` on the Python import path:

```sh
PYTHONPATH=build/smithy/source/smithplates/src python check_http.py
```

Expect `GET /health: 200 ok`. To change the response, edit `SystemApi` and
the assertion in `check_http.py`, not the [generated files](../usage/regeneration.md).
If the check fails, see [troubleshooting](../usage/troubleshooting.md).

Reuse `model/api.smithy` to [generate a TypeScript client](../usage/typescript.md)
or [add a Python module listing the operations](../usage/custom-templates.md#http-variant-add-a-python-module).
