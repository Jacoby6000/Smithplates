# Two services, one trace

Send a request through a FastAPI gateway, an HTTPX client and a second
FastAPI service to SQLite. Check that the spans share a trace ID and that
metrics still count requests when sampling is off.

## Generate the services

Use the [example build tools](../README.md#build-tools), Python 3.12+,
`uv`, Docker and curl with `--json` support. The Petstore `all` build skips
this demo. Start at the repository root:

```bash
cd example/python-otel
./generate.sh
uv sync --locked
```

Use `example/python-otel/` as the working directory in **every terminal**
below. Generation reads [model/](model/) and [the settings template](smithy-build.json.template).
It replaces `build/smithy/`. The generated Python package and migrations
stay in `build/smithy/source/smithplates/`, not in the application directory.

[demo.py](demo.py) owns the SDK providers, exporters, authentication and
`lookup` span. Each service installs providers once in its own process.
The apps mount generated routers with FastAPI's native telemetry disabled
to avoid duplicate observations.

## Start the collector and services

Use a local test environment without production `OTEL_*` settings or
automatic instrumentation. The [collector](collector.yaml) prints detailed
telemetry, including resource attributes. Keep all three processes running.

**Terminal 1 — collector:**

```bash
docker run --rm -p 127.0.0.1:4318:4318 \
  -v "$PWD/collector.yaml:/etc/otelcol/config.yaml:ro" \
  otel/opentelemetry-collector:0.130.0 --config=/etc/otelcol/config.yaml
```

**Terminal 2 — backend:** startup creates a temporary SQLite database,
applies the generated schema and inserts one record.

```bash
PYTHONPATH=build/smithy/source/smithplates/src .venv/bin/uvicorn demo:backend --factory --port 8001
```

**Terminal 3 — gateway:**

```bash
PYTHONPATH=build/smithy/source/smithplates/src .venv/bin/uvicorn demo:gateway --factory --port 8000
```

Wait for both servers to report startup complete. If imports or the schema
are missing, check the working directory and rerun generation.

## Compare two traces

In a fourth terminal, send a sampled parent, then omit the parent. The
double quotes inside the shell quotes make the body a JSON string.

```bash
curl --json '"example"' -H 'Authorization: Bearer demo' \
  -H 'traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01' \
  http://127.0.0.1:8000/items/1
curl --json '"example"' -H 'Authorization: Bearer demo' http://127.0.0.1:8000/items/1
```

Both responses should be `{"value":"sample"}`. Allow about five seconds
for export. If the responses succeed but no data arrives, check the
collector's port 4318 and the export errors in both Uvicorn terminals.

- Find the gateway SERVER span with trace ID `4bf92f3577b34da6a3ce929d0e0e4736`
  and parent span ID `00f067aa0ba902b7`. The second request starts a different
  trace with no parent.
- Follow the parent IDs: gateway SERVER → handler → `lookup` → HTTP CLIENT
  → backend SERVER → handler → repository CLIENT.
- Read each cumulative metric series once. Expect two `smithplates.db.operations`
  reads, one returned row per read, two `smithplates.db.transaction.commits`
  and six `smithplates.http.requests` (four server, two client).

Repeat the first curl with the final `-01` changed to `-00`. Parent-based
sampling should suppress additional spans, but you should still see one
more read and three more HTTP observations.

Stop both servers with Ctrl-C before stopping the collector. See the
[instrument catalog](../../docs/usage/python-opentelemetry.md) for signal
settings and the [language harnesses](../../language-test-harnesses/) for
automated checks.
