# OpenAPI reference client (Python)

Compare this asyncio client with the [Smithplates HTTPX client](../python/)
using the same FastAPI server and [shared HTTP cases](../tests/).

## Layout

```
openapi-reference-python/
  smithy-build.json.template     Smithy OpenAPI export settings
  smithy-build.json              Rendered OpenAPI config
  build/smithy/stage/project/model.json  Transformed model for export
  build-generated.sh             Wrapper for scripts/run-example-build.sh openapi-reference-python
  openapi/openapi.json           Exported OpenAPI document
  src/generated/client/          OpenAPI Generator asyncio client (`petstore_client`)
```

## Regenerate

From the repository root with the [example tools](../../CONTRIBUTING.md#tools-by-target):

```bash
./scripts/run-example-build.sh openapi-reference-python
```

Or run `./build-generated.sh` from `example/openapi-reference-python/`.
Set [`SMITHPLATES_BIN`](../petstore-smithy-spec/README.md#regenerate-the-petstore-examples)
to use an installed CLI. Otherwise Cargo builds the local generator.

1. Java Smithy flattens mixins and invokes `smithplates --openapi` on the
   petstore API. The Rust CLI writes the transformed `model.json`.
2. A second Smithy build reads that model and the rendered
   [OpenAPI config](smithy-build.json.template). The script copies the
   exported document to `openapi/openapi.json`.
3. [OpenAPI Generator](https://openapi-generator.tech/) 7.12.0 replaces
   `src/generated/client/`. The script downloads the JAR with `curl` on first use.

## Run shared HTTP tests

From the repository root, use `uv` and the generated [Python project](../python/).
The runner starts the server:

```bash
cd example/tests
./run-tests.sh openapi-reference-python python
```

## Client example

```python
import asyncio

from petstore_client import ApiClient, Configuration
from petstore_client.api.default_api import DefaultApi

async def main() -> None:
    configuration = Configuration(host="http://127.0.0.1:8080", ignore_operation_servers=True)
    api_client = ApiClient(configuration=configuration)
    api = DefaultApi(api_client)
    try:
        response = await api.health_check()
        print(response.to_dict())
    finally:
        await api_client.close()

asyncio.run(main())
```

Run from this directory with `PYTHONPATH=src/generated/client uv run python -c "..."`.
