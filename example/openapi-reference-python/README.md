# Compare Petstore with an OpenAPI Generator client

This asyncio client comes from OpenAPI Generator 7.12.0, not Smithplates'
HTTPX renderer. Run the same request against the [Python server](../python/)
with each client to investigate a binding difference.

## Run shared HTTP tests

From the repository root with Bash 4+, Python 3.12 and `uv`, use the
checked-in projects:

```bash
./example/tests/run-tests.sh openapi-reference-python python http-response-bindings
./example/tests/run-tests.sh python python http-response-bindings
```

Both runs should print `PASS http-response-bindings`. Each starts its own
server. If only the OpenAPI run fails, compare the
[DefaultApi adapter](../tests/targets/openapi-reference-python/run_case.py)
with the exported operation. The redirect steps use raw HTTP in both
runs. Omit the case name to run [all scenarios](../tests/).

## Regenerate

The exported document and client tree are [pinned references](../../docs/contributing/rust-parity.md).
Don't patch them by hand. With the [build tools](../README.md#build-tools)
and `curl`, start from a clean repository root:

```bash
python3 scripts/rust-parity/audit-baseline.py
./scripts/run-example-build.sh openapi-reference-python
python3 scripts/rust-parity/audit-baseline.py
git diff --exit-code -- example/openapi-reference-python
```

Expect both audits to verify the references and the diff to be empty.
`./build-generated.sh` in `example/openapi-reference-python/` runs the same
build without the audits. If regeneration differs, check each stage:

1. Java Smithy flattens mixins in the [API model](../petstore-smithy-spec/petstore/api/)
   and calls `smithplates --openapi`. The transformed model is
   `build/smithy/stage/project/model.json`.
2. A second Smithy build uses the [export settings](smithy-build.json.template)
   and **that model** to export `petstore.api#Petstore` as `restJson1`.
   The script copies `Petstore.openapi.json` to `openapi/openapi.json`.
3. The script downloads the generator JAR on first use and replaces
   `src/generated/client/` with the `petstore_client` package and metadata.

See [OpenAPI export](../../docs/usage/openapi.md) for your own service.

## Client example

For a direct call, [start the Python server](../python/README.md#run-the-server)
on port 8080. In another terminal in `example/openapi-reference-python/`, run:

```bash
PYTHONPATH=src/generated/client uv run python - <<'PY'
import asyncio
from petstore_client import ApiClient, Configuration
from petstore_client.api.default_api import DefaultApi

async def main():
    config = Configuration(host="http://127.0.0.1:8080", ignore_operation_servers=True)
    client = ApiClient(configuration=config)
    try:
        health = await DefaultApi(client).health_check()
        print(health.status)
    finally:
        await client.close()

asyncio.run(main())
PY
```

Expect `ok`. `ignore_operation_servers=True` keeps the request on the
local host you selected.
