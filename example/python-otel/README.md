# Two services, one trace

Use rustup, a C linker, JDK 17, Java Smithy CLI 1.71.0 or Coursier, uv,
Python 3.12+, Docker and curl. Start at the repository root:

```bash
./scripts/run-example-build.sh python-otel
cd example/python-otel
uv sync --locked
```

The script renders [`smithy-build.json.template`](smithy-build.json.template)
and runs the Rust CLI through Java Smithy's `run::smithplates`. It builds the
local binary if missing. After generator or bundled template changes, rebuild
with `cargo build --locked --bin smithplates --target-dir target` in `rust/`.
Generated files stay in `build/smithy/source/smithplates/`.

Run the remaining commands from `example/python-otel/` in each terminal.
The shared [model](model/) includes other integration cases; this demo uses
two HTTP operations and a SQLite read.

Start the collector in one terminal. The detailed exporter prints local test
data including SDK resource attributes. Use a clean environment without
production `OTEL_*` settings or automatic instrumentation.

```bash
docker run --rm -p 127.0.0.1:4318:4318 \
  -v "$PWD/collector.yaml:/etc/otelcol/config.yaml:ro" \
  otel/opentelemetry-collector:0.130.0 --config=/etc/otelcol/config.yaml
```

Run these in **separate terminals**. Each process installs its own SDK once.
The demo mounts generated routers on host apps with FastAPI native telemetry
disabled, matching the instrumented generated app factory.
The backend seeds a temporary SQLite database at startup.

```bash
PYTHONPATH=build/smithy/source/smithplates/src .venv/bin/uvicorn demo:backend --factory --port 8001
```

```bash
PYTHONPATH=build/smithy/source/smithplates/src .venv/bin/uvicorn demo:gateway --factory --port 8000
```

Send a sampled parent, then a request with no parent. The request body is
a JSON string. Both should return `{"value":"sample"}`.

```bash
curl --json '"example"' -H 'Authorization: Bearer demo' \
  -H 'traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01' \
  http://127.0.0.1:8000/items/1
curl --json '"example"' -H 'Authorization: Bearer demo' http://127.0.0.1:8000/items/1
```

Allow a batch interval (about five seconds). Match trace and parent span
IDs in collector output:

- The first gateway SERVER span has trace ID `4bf92f3577b34da6a3ce929d0e0e4736`
  and parent `00f067aa0ba902b7`. The second starts a different trace with no parent.
- Each chain runs gateway SERVER → handler → handwritten `lookup` → HTTP CLIENT
  → backend SERVER → handler → repository CLIENT. See [demo.py](demo.py).
- Expect two `smithplates.db.operations` reads, two
  `smithplates.db.transaction.commits` and six `smithplates.http.requests`
  (four server, two client). Each read contributes one returned row. Compare
  cumulative values once per series.
- Repeat the first command with flags `00` instead of `01`. With the demo's
  parent-based sampling, expect one more read and three HTTP observations
  without additional sampled spans.

Stop both servers, then the collector, with Ctrl-C. See the
[instrument catalog and migration guide](../../docs/usage/python-opentelemetry.md).
