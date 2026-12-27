# Python OpenTelemetry

Enable tracing and metrics at generation time. The application owns collection
and export. [Run the two-service example](../../example/python-otel/) to follow
a request through handwritten code, async HTTPX and SQLite.

## Enable or migrate

Merge this fragment into `python` in [settings.json](configuration.md),
keeping your existing targets and output paths. [Rerun the generator](rust-run.md)
to update the helpers and call sites together.

```json
{
  "openTelemetry": { "enabled": true },
  "http": {
    "server": { "openTelemetry": { "traces": false } },
    "client": { "openTelemetry": { "metrics": false } }
  },
  "sql": { "openTelemetry": { "enabled": false } }
}
```

Here the server is metrics-only, the client traces-only and SQL disabled.
Remove those three overrides for both signals everywhere. WebSockets follow
their respective HTTP target. Each boolean resolves independently: target →
Python → defaults (`enabled: false`, `traces: true`, `metrics: true`).
`enabled` gates both signals. A target may enable itself when Python is off.
Disabling both signals also disables generation. These settings apply only
to Python.

| Effective mode | Generated spans and W3C propagation | Generated metrics |
|---|---|---|
| Both | Yes | Yes |
| Traces only | Yes | No |
| Metrics only | No | Yes, regardless of ambient sampling |
| Disabled | No | No |

The switches do not control handwritten instrumentation. For example, a
metrics-only server does not establish a parent for a traces-only client.

Regenerate into clean output directories, including when rolling back. With
all targets disabled, existing applications need no OpenTelemetry packages.
Enabled generated code requires `opentelemetry-api>=1.30,<2` in addition to
the [HTTP](http-plugin.md) or [SQL](sql-plugin.md) dependencies. Use
`websockets>=15` for anonymous WebSockets and `websockets>=17.4` for bearer
credentials. The
[example lock](../../example/python-otel/uv.lock) uses Python 3.12+, FastAPI
0.168.1, HTTPX 0.29.0, aiosqlite 0.22.1 and OpenTelemetry 1.46.1. The
[integration lock](../../language-test-harnesses/python-otel/uv.lock) also
covers HTTPX2 2.18.1, psycopg 3.3.10 and websockets 17.4.
Handler, verifier and repository calls need no new arguments.

## Runtime ownership

- Generated code looks up tracers and meters through the API. Without
  providers, calls still work but no data is recorded or exported. A valid
  propagated context can survive a non-recording span; the API alone does
  not mint fresh trace IDs. Providers without exporters do not send data.
- Install providers once per process before serving requests. The
  [example](../../example/python-otel/demo.py) uses `opentelemetry-sdk>=1.30,<2`
  and `opentelemetry-exporter-otlp-proto-http>=1.30,<2` with matching versions,
  distinct `service.name` resources and shutdown on lifespan exit. Applications
  choose samplers, readers, processors and destinations. Metrics do not depend
  on the trace sampling decision.
- If a distribution already installs providers, reuse them. Disable overlapping
  FastAPI/ASGI, HTTPX and DB driver instrumentation or disable the corresponding
  generated target. Otherwise a call can produce extra spans, duplicate
  measurements, competing header injection or driver SQL capture.

With either generated signal enabled, the generated `create_app` disables
FastAPI native tracing, metrics, logs and automatic configuration. When
mounting routers yourself, including via `configure_services`, make the same
choice on the host app as in the FastAPI 0.168.1 demo:

```python
app = FastAPI(telemetry={
    "tracing": False, "metrics": False, "logs": False, "auto_configure": False,
})
```

## Context and trust

With tracing enabled, matched FastAPI routes (factory or included router)
extract W3C `traceparent` and `tracestate` into a clean context before
validation and authentication. A valid parent continues its trace. Missing
or malformed parents start independent roots with an SDK. The SERVER span
covers the route; an INTERNAL span is current during handler execution.
Context is restored on exit, including cancellation. Unmatched requests and
rejections before routing are outside this boundary. A response sent by an
outer exception handler after the route exits cannot supply a status or
body size to that observation. An escaping exception still counts as a
server fault even if that handler later maps it to another status.

Sync and async HTTPX/HTTPX2 clients start a CLIENT span from current context
or a new root. Generated injection removes stale tracing headers case-insensitively
on a request-local copy and writes the current W3C fields, even when unsampled.
Caller defaults are not mutated. Metrics-only and disabled targets do no
generated extraction or injection; manually supplied headers may still travel.

Treat trace IDs, sampling flags and vendor state as untrusted. Strip external
context at ingress if callers must not choose parents or influence sampling.
Generated propagation excludes baggage. Avoid sending trace context across
untrusted egress boundaries. Generated telemetry uses modeled names and
route templates, not raw paths, credentials, header values, message bodies,
SQL, bind values, DSNs, records or exception text. Review application spans,
SDK resources, logs and other instrumentations separately.

Regular awaited work inherits the active span. For example, inside a handler:

```python
from opentelemetry import trace

with trace.get_tracer("app").start_as_current_span(
    "lookup", record_exception=False, set_status_on_exception=False
):
    return await client.get_record(id_)
```

For an in-process queue, capture at submission and restore the worker's
previous context even when work fails:

```python
from opentelemetry import context

def submit(queue, job):
    queue.put((context.get_current(), job))

def run_one(queue):
    parent, job = queue.get()
    token = context.attach(parent)
    try:
        job()
    finally:
        context.detach(token)
        queue.task_done()
```

Across processes, use a protocol-defined W3C carrier instead of serializing
the local context.

### Repository transactions

PostgreSQL and SQLite operations create CLIENT spans under current work, or
roots when standalone. By default each method runs its own transaction and
records the transaction outcome on the operation span. To group operations
under a transaction CLIENT span, use the enabled output's `transaction`
helper and a repository bound to the same application-owned connection:

```python
from generated.fixture.db.sqlite.sqlite_transaction_run import transaction

async with transaction(connection) as tx:
    created = await repo.create_record("sample", transaction=tx)
    row = await repo.read_record(created.id, transaction=tx)
```

For PostgreSQL import `transaction` from the generated
`postgres.psycopg_transaction_run` module. Pass `transaction=tx` on **every**
call to reuse the scope. Supplied transactions skip the per-method runner;
each operation still contributes its own timing when metrics are enabled.
The application closes the connection.

### WebSockets

Handshake spans end at upgrade or rejection. The generated Python client can
send W3C handshake headers; peers without header support may start independent
traces. Reconnects are new attempts. The endpoint observes its own upgrade.
To include pre-route denials, install the generated `websocket_routes`
middleware **after** other middleware, before startup, with the same prefix:

```python
app.include_router(build_websocket_router(handlers, carrier=codec), prefix="/v1")
install_websocket_telemetry(app, prefix="/v1")
```

Frames are unchanged by default. A connection does not make every message
part of the handshake trace. Omit `carrier` unless the protocol reserves
metadata. For per-message propagation, enable
tracing on both sides and pass `carrier=codec` to `build_websocket_router`
and the generated WebSocket client constructor. Implement:

- `encode(frame: Frame, headers: dict[str, str]) -> Frame` wraps payload and W3C fields.
- `decode(frame: Frame) -> tuple[Frame, dict[str, str]]` unwraps that message only.

`Frame` is `str | bytes`. Agree on framing and validate metadata at both ends.
Metrics-only adapters ignore the codec. With tracing, a codec creates
PRODUCER send and CONSUMER receive spans. Without one, generated incoming
message scopes use a clean context. The server runs its modeled message
handler inside the receive scope. On the client, `await connection.receive()`
and iteration leave that scope before returning. To parent application work
to the received message, use:

```python
async with connection.receive_scoped() as message:
    await process(message)
```

Close connections explicitly or use their async context manager.

## Instrument catalog

Names and units below precede exporter translation. Scopes:
`smithplates.http.server`, `smithplates.http.client`, `smithplates.db` and
`smithplates.websocket`. Durations are seconds (`s`), sizes bytes (`By`).

### HTTP

Labels: `smithplates.http.side` (`server` or `client`), `smithplates.service`,
`smithplates.operation`, `http.route`, `http.request.method`. Completed
observations add `http.response.status_code` when known. Server sizes count
completed ASGI body streams; client sizes use available request and response
content. These are not wire byte counts. Missing samples do not imply empty
bodies. Client observation spans request construction through response
parsing, after modeled header, path and query preparation.

| Instrument | Kind | Unit |
|---|---|---|
| `http.server.request.duration`, `http.client.request.duration` | histogram | `s` |
| `http.server.active_requests` | up/down counter | `{request}` |
| `http.server.request.body.size`, `http.client.request.body.size` | histogram | `By` |
| `http.server.response.body.size`, `http.client.response.body.size` | histogram | `By` |
| `smithplates.http.requests` | counter | `{request}` |

Each failed observation (including upgrade attempts) increments **one**
counter below, unit `{request}`. Apply the first matching rule. A caller
and receiver observe separate boundaries and may know different causes.

| Counter | Condition |
|---|---|
| `smithplates.http.failures.cancelled` | Cancellation |
| `smithplates.http.failures.transport` | Client network failure or timeout |
| `smithplates.http.failures.server` | Unexpected server or verifier fault, server transport fault, or 5xx |
| `smithplates.http.failures.auth` | Explicit authentication rejection |
| `smithplates.http.failures.validation` | Explicit input validation failure |
| `smithplates.http.failures.auth` | Otherwise 401 or 403 |
| `smithplates.http.failures.validation` | Otherwise 422 |
| `smithplates.http.failures.client` | Other client errors or 4xx |
| `smithplates.http.failures.decode` | Client parsing failure after a 2xx response |

Modeled 404 and 503 responses count as `client` and `server` respectively,
even when returned as values. A timeout receiving a response differs from
receiving a 504 (`server`). Mapping an exception to a response does not
increment a second counter. HTTP CLIENT spans mark classified failures as
errors. HTTP SERVER spans mark server faults and cancellations as errors;
ordinary 4xx responses still increment the corresponding failure counter.

### SQL

All series use `db.system.name` (`postgresql` or `sqlite`) and `smithplates.outcome`. Operations,
including row histograms, also use `smithplates.repository` and
`smithplates.operation`.

| Instrument | Kind | Unit |
|---|---|---|
| `db.client.operation.duration` | histogram | `s` |
| `smithplates.db.operations` | counter | `{operation}` |
| `smithplates.db.errors` | counter | `{error}` |
| `smithplates.db.rows.returned`, `smithplates.db.rows.affected` | histogram | `{row}` |
| `smithplates.db.transaction.duration` | histogram | `s` |
| `smithplates.db.transaction.commits`, `smithplates.db.transaction.rollbacks` | counter | `{transaction}` |

Each logical operation contributes one count and duration (`success`, `error`
or `cancelled`); only `error` increments errors. Returned counts use observed
fetches (zero or one for a single fetch, materialized row count where
available). Affected counts use nonnegative mutation cursor row counts.
A write with `RETURNING` can record both. A known empty read records zero;
an unknown count is absent. No extra query or iterator consumption is needed.
Row evidence can survive a later commit failure; it does not prove persistence.

Transaction counters require confirmed actions. A failed SQLite commit
followed by successful rollback can increment rollbacks with `commit_failed`;
failed rollback does not count as success. Check duration outcomes for
`begin_failed`, `commit_failed`, `rollback_failed`, `committed`, `rolled_back`,
`savepoint` and `unknown`. PostgreSQL savepoints and uncertain transitions
do not increment outer commit or rollback counts.

### WebSockets

Base labels: `smithplates.websocket.side`, `smithplates.service`,
`smithplates.operation`. Upgrades use HTTP metrics; connection metrics begin
on acceptance. No connection IDs, close reasons or frame contents are labels.

| Instrument | Kind | Unit | Extra label |
|---|---|---|---|
| `smithplates.websocket.active_connections` | up/down counter | `{connection}` | — |
| `smithplates.websocket.connection.duration` | histogram | `s` | `smithplates.websocket.outcome` |
| `smithplates.websocket.messages` | counter | `{message}` | `smithplates.websocket.direction` |
| `smithplates.websocket.message.size` | histogram | `By` | `smithplates.websocket.direction` |
| `smithplates.websocket.errors` | counter | `{error}` | `smithplates.websocket.outcome` |

Directions are `send` and `receive`. Sizes include any carrier envelope and
use UTF-8 bytes for text. Close codes 1000, 1001 and 1005 count as `closed`
without an error. Other outcomes include `disconnect`, `decode`, `transport`,
`error` and `cancelled`. Client I/O or decode errors can increment errors
without ending the session, so errors are not a count of failed connections.

### Aggregation examples

- For server failure fraction, filter both numerator and denominator to
  `smithplates.http.side=server` and the same operation. Divide the sum of
  interval increases across all seven failure counters by the increase in
  `smithplates.http.requests`. For server faults alone use only `.server`.
  Skip empty windows. Do not add client and server series for one request.
- For p95 latency merge same-unit histogram buckets across instances before
  computing the percentile. For mean known rows per read, divide the increase
  in the returned-row histogram sum by its count increase, not total reads.
- Sum current active values across replicas, not across time. For received
  bytes sum message-size histogram sum deltas on one side with direction
  `receive`. Account for resets when differencing cumulative exports.
