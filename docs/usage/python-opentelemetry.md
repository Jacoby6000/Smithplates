# Python OpenTelemetry

Choose which generated calls to observe, then configure your application
to record and export the data. To check an existing deployment, go to the
[instrument catalog](#instrument-catalog) or compare a request with the
[two-service example](../../example/python-otel/).

## Enable or migrate

1. Choose traces, metrics or both for each Python target. To follow one
   request from a FastAPI handler through an HTTP client to SQL, enable
   traces at **every** step. WebSockets follow the HTTP target on their side.
2. Set `python.openTelemetry` in `settings.json`. Override only the fields
   that differ on the server, client or SQL target. See
   [configuration](configuration.md#python-opentelemetry) for defaults and
   precedence.

**Fragment — merge into the existing `python` object** without removing
your targets' libraries, dialects or outputs:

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

| Target in this example | Generated spans and W3C propagation | Generated metrics |
| --- | --- | --- |
| FastAPI server | No | Yes, even for unsampled requests |
| HTTPX or HTTPX2 client | Yes | No |
| SQL repositories | No | No |

The server here won't establish a trace parent for the client. Remove
all three target overrides for both signals everywhere. A target can also
enable itself when the Python default is off. `enabled: false` or turning
off both signals disables instrumentation for that target.

3. [Regenerate](rust-run.md) into clean output directories. Package the
   new call sites and the `_otel*.py` helpers under `smithplates/codegen/`
   together. The HTTP and SQL providers own their telemetry decks; shared
   `_otel.py` bytes are identical, so identical generated paths combine once.
   With [split HTTP output](http-plugin.md#split-http-output), include the
   runtime distribution. Your handlers, verifiers and repository methods need
   no extra telemetry arguments.
4. Add `opentelemetry-api>=1.30,<2` to the application's normal
   [HTTP](support.md#http-bindings-and-runtime-requirements) or
   [SQL](sql-plugin.md) dependencies. For Python WebSocket clients use
   `websockets>=15` for anonymous connections and `>=17.4` for bearer auth.
   [Check the client package](python-client-bindings.md#standalone-type-checking)
   with the same lock you use for plain clients. The generated helpers
   export the tracing API explicitly and type WebSocket frames and receives.

To roll back, disable all targets and regenerate into a fresh directory.
Generated code then needs no OpenTelemetry installation. Keep dependencies
used by your own instrumentation.

## Runtime ownership

Install providers once per process **before** serving requests. Reuse
providers your distribution already installs. Generated modules use the
API; they never install a provider, sampler, reader, processor or exporter.

| If you have… | Expect… |
| --- | --- |
| API only | Calls still work. A valid parent can propagate through a non-recording span, but the API alone won't create fresh trace IDs or export data. |
| Providers without exporters | No delivery to a collector. Configure a span processor and a metric reader with the relevant exporters. |
| Overlapping FastAPI, ASGI, HTTP client or driver instrumentation | Possible duplicate spans, double counting, competing trace headers or driver SQL capture. Disable the overlap or the generated target. |

For OTLP over HTTP, follow [the example's provider setup](../../example/python-otel/demo.py).
It uses matching `opentelemetry-sdk` and `opentelemetry-exporter-otlp-proto-http`
versions in `>=1.30,<2`, distinct `service.name` resources and provider
shutdown on lifespan exit. You choose sampling and destinations. Sampling
out a trace does not suppress metrics.

When either server signal is on, `create_app` disables FastAPI's native
tracing, metrics, logs and automatic configuration. If you call
`configure_services` or include routers yourself, make the same choice.

**Fragment — host app using FastAPI 0.168.1:**

```python
from fastapi import FastAPI

app = FastAPI(telemetry={
    "tracing": False, "metrics": False, "logs": False, "auto_configure": False,
})
```

### Verify a complete trace

Run the [local example](../../example/python-otel/) in a clean test
environment. Use its collector, gateway and backend, then send the two
sample requests. Both should return `{"value":"sample"}`.

- After the export interval, follow gateway SERVER → handler → `lookup` →
  HTTP CLIENT → backend SERVER → handler → SQLite CLIENT. The first
  request inherits the supplied parent; the second starts a new trace.
- For two calls, expect six HTTP observations (four server, two client),
  two database reads and two commits. If counts double, check for overlapping
  instrumentation. If no data arrives, check providers, exporters and endpoints
  before changing the model.
- Repeat with an unsampled parent. With the example's parent-based sampler,
  you should see three more HTTP observations and one read but no new
  sampled spans.

For compatible versions, compare the [example lock](../../example/python-otel/uv.lock)
(Python 3.12+, FastAPI 0.168.1, HTTPX 0.29.0, aiosqlite 0.22.1,
OpenTelemetry 1.46.1). Other tested transports and drivers include HTTPX2
2.18.1, psycopg 3.3.10 and websockets 17.4.

## Context and trust

Treat incoming trace IDs, sampling flags and vendor state as untrusted.
Strip external context at ingress if callers must not choose parents or
influence sampling. Don't propagate context to an untrusted destination.

| Boundary with tracing enabled | Which context is current? |
| --- | --- |
| Matched FastAPI route | The SERVER span extracts only W3C `traceparent` and `tracestate` into a clean context before validation and auth. With an SDK, missing, duplicate or malformed parents start new traces. |
| Handler | An INTERNAL span covers the implementation. Awaited work inherits it. The route restores the previous context on exit, even on cancellation. |
| Sync or async HTTPX/HTTPX2 | A CLIENT span uses the current parent or starts a root. Injection removes stale W3C headers case-insensitively on the request copy and writes current context, even when unsampled. Client defaults don't change. |

Metrics-only and disabled targets neither extract nor inject context.
Manually supplied headers can still travel. Generated propagation excludes
baggage. Generated spans and metrics use modeled names and route templates,
not raw paths, credentials, header values, bodies, SQL, binds, DSNs, records
or exception text. Review your own spans, resources, logs and other
instrumentation separately.

**Fragment — inside an async handler** with a generated `client` and `id_`:

```python
from opentelemetry import trace

with trace.get_tracer("app").start_as_current_span(
    "lookup", record_exception=False, set_status_on_exception=False
):
    return await client.get_record(id_)
```

The outgoing CLIENT span now belongs to `lookup`. For work handed to an
in-process queue, capture context at submission and restore the worker's
previous context in `finally`.

**Fragment — synchronous queue and callable jobs:**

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

Across processes, send W3C fields in the protocol's metadata instead of
serializing the local context.

### Repository transactions

A PostgreSQL or SQLite repository call creates a CLIENT span under current
work, or a root if called alone. By default each method runs its own
transaction and records the transaction outcome on the operation span.

To group calls, use the generated `transaction` helper. Bind the repository
to the **same connection** and pass `transaction=tx` on every call.

**Fragment — async code using the example's SQLite repository** and an
application-owned test connection. This inserts a row.

```python
from generated.fixture.db.sqlite.sqlite_transaction_run import transaction

async with transaction(connection) as tx:
    created = await repo.create_record("sample", transaction=tx)
    row = await repo.read_record(created.id, transaction=tx)
```

For PostgreSQL, import `transaction` from `postgres.psycopg_transaction_run`
under the same generated database namespace. Expect one transaction CLIENT
span with two operation children. Each call skips its own transaction runner
but still contributes operation timing. You close the connection.

### WebSockets

Each connection attempt has its own HTTP upgrade observation. Handshake
spans end at acceptance or rejection, not when the socket closes. The
Python client can send W3C handshake headers; peers without header support
may start separate traces.

The [generated endpoint](http/websockets.md) observes its own upgrade.
To include denials before routing, install the service's `websocket_routes`
middleware **after** other middleware, before startup, with the router's prefix.

**Fragment — app startup** with both functions imported from `websocket_routes`:

```python
app.include_router(build_websocket_router(handlers), prefix="/v1")
install_websocket_telemetry(app, prefix="/v1")
```

Frames stay unchanged by default. Incoming messages use a clean context
when tracing, not the handshake's context. To propagate a trace **per
message**, reserve metadata in your protocol, enable tracing at both ends
and pass `carrier=codec` to both `build_websocket_router` and the generated
WebSocket client. Agree on the envelope and validate metadata at both ends.

| Implement for `Frame` = `str \| bytes` | Effect |
| --- | --- |
| `encode(frame: Frame, headers: dict[str, str]) -> Frame` | Wrap the payload and W3C fields on send (PRODUCER span). |
| `decode(frame: Frame) -> tuple[Frame, dict[str, str]]` | Unwrap one payload and its parent on receive (CONSUMER span). |

Metrics-only adapters ignore the codec. The server dispatches inside the
receive scope. On the client, `receive()` and iteration leave that scope
before you get the message. To parent your work to it, use the scoped API.

**Fragment — inside an open Python connection** with a modeled output:

```python
async with connection.receive_scoped() as message:
    await process(message)
```

The message retains its generated output type. Close the connection
explicitly or use its async context manager.

## Instrument catalog

Use these names **before** exporter translation. Durations are seconds
(`s`); sizes are bytes (`By`). Filter by scope and side before aggregating.

### HTTP

Scopes: `smithplates.http.server`, `smithplates.http.client`. Each series
has `smithplates.http.side` (`server` or `client`), `smithplates.service`,
`smithplates.operation`, `http.route` and `http.request.method`. Completed
observations add `http.response.status_code` when known.

| Instrument | Kind | Unit |
| --- | --- | --- |
| `smithplates.http.requests` | Counter | `{request}` |
| `http.server.active_requests` | Up/down counter | `{request}` |
| `http.server.request.duration`, `http.client.request.duration` | Histogram | `s` |
| `http.server.request.body.size`, `http.client.request.body.size` | Histogram | `By` |
| `http.server.response.body.size`, `http.client.response.body.size` | Histogram | `By` |

Server measurements cover matched routes, not unmatched requests or
rejections before routing. Sizes count completed ASGI body streams. If an
outer handler sends a response after the route exits, the route can't
record that status or size. An escaping exception still counts as a
server fault. The client observes request construction through parsing
after preparing modeled headers, path and query. It measures available
content. Neither side counts network bytes; a missing size isn't a zero.

For each failed observation, including an upgrade, read the **first**
matching counter below. Each uses `{request}`. Mapping an exception to
a response doesn't increment a second counter.

| In priority order | Counter |
| --- | --- |
| Cancellation | `smithplates.http.failures.cancelled` |
| Client timeout or network failure | `smithplates.http.failures.transport` |
| Server or verifier fault, server transport failure or 5xx | `smithplates.http.failures.server` |
| Explicit auth rejection | `smithplates.http.failures.auth` |
| Explicit input validation failure | `smithplates.http.failures.validation` |
| Otherwise 401 or 403 | `smithplates.http.failures.auth` |
| Otherwise 422 | `smithplates.http.failures.validation` |
| Other client errors or 4xx | `smithplates.http.failures.client` |
| Client parse failure after 2xx | `smithplates.http.failures.decode` |

A returned 404 model still counts as `client`; a returned 503 or 504
counts as `server`, unlike a local timeout. CLIENT spans mark classified
failures as errors. HTTP SERVER spans mark server faults and cancellations
as errors, not ordinary 4xx responses. The two sides can see different causes.

### SQL

Scope: `smithplates.db`. Filter by `db.system.name` (`postgresql` or
`sqlite`) and `smithplates.outcome`. Operations and row histograms also
carry `smithplates.repository` and `smithplates.operation`.

| Instrument | Kind | Unit |
| --- | --- | --- |
| `smithplates.db.operations` | Counter | `{operation}` |
| `db.client.operation.duration` | Histogram | `s` |
| `smithplates.db.errors` | Counter | `{error}` |
| `smithplates.db.rows.returned`, `smithplates.db.rows.affected` | Histogram | `{row}` |
| `smithplates.db.transaction.duration` | Histogram | `s` |
| `smithplates.db.transaction.commits`, `smithplates.db.transaction.rollbacks` | Counter | `{transaction}` |

- Count each logical operation once, with one duration and outcome
  `success`, `error` or `cancelled`. Only `error` increments errors.
- Returned rows come from observed fetches: zero or one for a single fetch,
  otherwise the available materialized count. Affected rows use nonnegative
  mutation cursor counts. A `RETURNING` write can contribute both. Unknown
  counts are absent; helpers don't query again or consume an iterator.
  A row sample can precede a commit failure and doesn't prove persistence.
- Count only confirmed commits and rollbacks. For example, a failed SQLite
  commit followed by a successful rollback increments rollbacks with
  `commit_failed`. A failed rollback doesn't. Inspect duration outcomes:
  `begin_failed`, `commit_failed`, `rollback_failed`, `committed`,
  `rolled_back`, `savepoint` and `unknown`. PostgreSQL savepoints and
  uncertain transitions don't count as outer commits or rollbacks.

### WebSockets

Scope: `smithplates.websocket`. Every series uses `smithplates.websocket.side`,
`smithplates.service` and `smithplates.operation`. Connection measurements
start at acceptance. Look under HTTP for upgrades. You won't find connection
IDs, close reasons or frame contents in the labels.

| Instrument | Kind | Unit | Additional label |
| --- | --- | --- | --- |
| `smithplates.websocket.active_connections` | Up/down counter | `{connection}` | None |
| `smithplates.websocket.connection.duration` | Histogram | `s` | `smithplates.websocket.outcome` |
| `smithplates.websocket.errors` | Counter | `{error}` | `smithplates.websocket.outcome` |
| `smithplates.websocket.messages` | Counter | `{message}` | `smithplates.websocket.direction` |
| `smithplates.websocket.message.size` | Histogram | `By` | `smithplates.websocket.direction` |

Directions are `send` and `receive`. Sizes include the carrier envelope
and count UTF-8 bytes for text. Codes 1000, 1001 and 1005 count as `closed`
without an error. Other outcomes include `disconnect`, `decode`, `transport`,
`error` and `cancelled`. Client I/O or decoding errors can increment errors
without ending a session. Don't use errors as a failed-connection count.

### Aggregation examples

| Question | Calculation |
| --- | --- |
| What fraction of server calls failed? | Filter both sides of the ratio to `smithplates.http.side=server` and one operation. Divide the sum of increases across the seven distinct failure counters by the increase in `smithplates.http.requests`. For server faults use only `.server`. Skip empty windows. |
| What's p95 latency? | Merge same-unit histogram buckets across replicas **before** computing the percentile. |
| How many known rows per read? | Divide the returned-row histogram sum increase by its count increase, not all reads. |
| How many connections are active? | Sum current values across replicas, not over time. |
| How many bytes arrived? | On one side, sum message-size histogram sum deltas for `receive`. Account for resets when differencing cumulative exports. |
