import asyncio
import socket
import sqlite3
from collections import Counter
from contextlib import nullcontext

import aiosqlite
import psycopg
import pytest
import websockets.version
from opentelemetry import trace
from opentelemetry.trace import SpanKind
from websockets.asyncio.client import connect
from websockets.exceptions import InvalidStatus

from generated.fixture.api.backend.client.records_client import RecordsApiClient
from generated.fixture.api.gateway.client.operation_bindings import AuthCredential
from generated.fixture.api.gateway.client.websocket_client import GatewayWebsocketClient
from generated.fixture.api.transfers import app_factory as transfers
from generated.fixture.api.transfers.api_exception_handler import DefaultFallbackApiExceptionHandler
from generated.fixture.api.transfers.apis.files_api_base import FilesApiServiceProtocol
from generated.fixture.api.transfers.client.files_client import FilesApiClient
from generated.fixture.api.transfers.client.files_sync_client import FilesApiClient as SyncFilesApiClient
from generated.fixture.api.item import Item
from generated.fixture.db.postgres.record_repository_psycopg import RecordRepositoryPsycopgService
from generated.fixture.db.sqlite.record_repository_aiosqlite import RecordRepositoryAiosqliteService
from loopback import PAYLOAD, ROW, TOKEN, VARIANT, Records, application, lookup, serve, transport

FAILURES = "smithplates.http.failures."
REQUESTS = "smithplates.http.requests"
OPERATIONS = "smithplates.db.operations"
ACTIVE = "http.server.active_requests"
WS = "smithplates.websocket."
TRACES = VARIANT != "metrics"
METRICS = VARIANT != "traces"


@pytest.fixture
async def repository(request, generated_root):
    dialect = getattr(request, "param", "sqlite")
    ddl = (generated_root / f"db/migrations/{dialect}/v1_initial_schema.sql").read_text()
    if dialect == "postgres":
        dsn = request.getfixturevalue("postgres_server")
        async with await psycopg.AsyncConnection.connect(dsn, autocommit=True) as connection:
            await connection.execute(ddl.replace("CREATE TABLE", "CREATE TEMP TABLE"))
            yield RecordRepositoryPsycopgService(connection)
    else:
        async with aiosqlite.connect(":memory:") as connection:
            await connection.executescript(ddl)
            yield RecordRepositoryAiosqliteService(connection)


def counters(telemetry):
    values = Counter()
    for metric in telemetry.metrics():
        if metric.name.startswith(FAILURES):
            assert metric.unit == "{request}"
        for point in metric.data.data_points:
            side = point.attributes.get("smithplates.http.side")
            if hasattr(point, "value"):
                values[metric.name, side] += point.value
    return values


def assert_idle(telemetry, name=ACTIVE):
    points = telemetry.points(name)
    assert bool(points) == METRICS
    assert all(point.value == 0 for point in points)
    assert not trace.get_current_span().get_span_context().is_valid


def assert_private(telemetry):
    exported = [span.to_json() for span in telemetry.spans()]
    for metric in telemetry.metrics():
        for point in metric.data.data_points:
            labels = point.attributes
            exported.append(str(labels))
            if "http.route" in labels:
                assert labels["http.route"] in {
                    "/items/{id}", "/v1/items/{id}", "/records/{id}", "/events/{id}", "/events/{id_}",
                    "/private/{id_}", "/optional/{id_}", "/events", "/query-events", "/contents", "/export",
                }
            assert not {"url.full", "url.path", "db.query.text", "db.statement", "exception.message"} & labels.keys()
    text = "\n".join(exported)
    for value in (TOKEN, PAYLOAD, ROW, "private-identity", "private-channel", "private-invalid", "private-signature",
                  "INSERT INTO", "SELECT records", "Traceback (most recent call last)"):
        assert value not in text


def parent(index, sampled=True):
    return f"00-{index:032x}-{index + 100:016x}-{int(sampled):02x}"


async def test_signed_and_streaming_transfers(telemetry):
    raw = b' { "name": "private-body-value" }\n'
    verified = []

    class Signatures:
        def sign(self, payload):
            assert payload == raw
            return "private-signature"

        async def verify(self, signature, payload):
            if signature == "fault":
                raise RuntimeError("verifier fault")
            verified.append(payload)
            return signature == self.sign(payload)

    class Files(FilesApiServiceProtocol):
        def resolve_auth(self, scheme_id):
            return AuthCredential(scheme_id, TOKEN)

        async def verify(self, credential):
            return "private-identity" if credential.value == TOKEN else None

        async def receive(self, auth_, auth, body):
            assert auth_.identity == "private-identity"
            assert auth == "private-signature"
            return body

        async def receive_query(self, auth_, auth, formats, body):
            assert formats is None
            return await self.receive(auth_, auth, body)

        async def store(self, auth_, auth):
            assert auth_.identity == "private-identity"
            assert b"".join([chunk async for chunk in auth]) == raw
            return Item(value="stored")

        async def fetch(self, auth, request, services, get_auth_verifier_, authenticate_required_request_):
            assert auth.identity == "private-identity"
            assert request == ["raw", "binary"]
            assert (services, get_auth_verifier_, authenticate_required_request_) == ("files", "yes", "required")
            return chunks()

        async def export(self, auth, request):
            assert request is None
            return chunks()

    async def chunks():
        yield raw[:5]
        yield raw[5:]

    files, signatures = Files(), Signatures()
    app = transfers.create_app(transfers.ApiServices(files), DefaultFallbackApiExceptionHandler(),
                               files, signature_verifier=signatures, max_body_bytes=64)
    async with serve(app) as url, transport.AsyncClient(trust_env=False) as connection:
        before = counters(telemetry)
        rejected = await connection.post(url + "/events", content=raw, headers={"X-Signature": "private-signature"})
        assert rejected.status_code == 401
        headers = {"Authorization": f"Bearer {TOKEN}", "X-Signature": "private-signature"}
        for path in ("/events", "/contents"):
            assert (await connection.post(url + path, content=b"x" * 65, headers=headers)).status_code == 413
        headers["X-Signature"] = "fault"
        assert (await connection.post(url + "/events", content=raw, headers=headers)).status_code == 500
        assert not verified
        client = FilesApiClient(connection, url, files, signature_signer=signatures)
        assert await client.receive(body=raw) == raw
        defaults = {"lang": ["en", "fr"], "sig": "stale", "format": "old"}
        connection.params = defaults
        assert await client.receive_query(body=raw, formats=[]) == raw
        connection.params = {}
        with transport.Client(trust_env=False, params=defaults) as sync:
            sender = SyncFilesApiClient(sync, url, files, signature_signer=signatures)
            assert await asyncio.to_thread(sender.receive_query, body=raw, formats=[]) == raw
        assert verified == [raw, raw, raw]
        assert await client.store(auth=chunks()) == Item(value="stored")
        async with client.fetch(
            request=["raw", "binary"], services="files", get_auth_verifier_="yes", authenticate_required_request_="required"
        ) as data:
            assert b"".join([chunk async for chunk in data]) == raw
        connection.headers["Content-Type"] = "text/plain"
        async with client.export(request=None) as data:
            assert b"".join([chunk async for chunk in data]) == raw
        assert connection.headers["Content-Type"] == "text/plain"
    if METRICS:
        delta = counters(telemetry) - before
        assert delta[FAILURES + "auth", "server"] == 1
        assert delta[FAILURES + "client", "server"] == 2
        assert delta[FAILURES + "server", "server"] == 1
    assert_private(telemetry)
    assert_idle(telemetry)


@pytest.mark.parametrize("mode", ["sync", "async"])
@pytest.mark.parametrize("failure", ["sink", "handled", "propagated"])
async def test_download_failure_boundary(telemetry, mode, failure):
    class Credentials:
        def resolve_auth(self, scheme_id):
            return AuthCredential(scheme_id, TOKEN)

    def chunks():
        yield b"first"
        raise transport.ReadError("stream failed")

    async def async_chunks():
        for chunk in chunks():
            yield chunk

    before = counters(telemetry)
    response = transport.Response(200, content=chunks() if mode == "sync" else async_chunks())
    params = dict(request=None, services=None, get_auth_verifier_=None, authenticate_required_request_=None)
    mock = transport.MockTransport(lambda _: response)
    sink = failure == "sink"
    handled = failure == "handled"
    error = pytest.raises(ValueError if sink else transport.ReadError, match="sink failed" if sink else "stream failed")
    with nullcontext() if handled else error:
        if mode == "sync":
            with transport.Client(transport=mock) as connection:
                with SyncFilesApiClient(connection, "http://test", Credentials()).fetch(**params) as data:
                    assert next(data) == b"first"
                    if sink:
                        raise ValueError("sink failed")
                    with error if handled else nullcontext():
                        next(data)
        else:
            async with transport.AsyncClient(transport=mock) as connection:
                async with FilesApiClient(connection, "http://test", Credentials()).fetch(**params) as data:
                    assert await anext(data) == b"first"
                    if sink:
                        raise ValueError("sink failed")
                    with error if handled else nullcontext():
                        await anext(data)
    assert response.is_closed
    delta = counters(telemetry) - before
    if METRICS:
        assert delta[REQUESTS, "client"] == 1
        assert delta[FAILURES + "decode", "client"] == 0
        assert delta[FAILURES + "transport", "client"] == int(not sink)
    if TRACES:
        span, = telemetry.spans()
        assert span.attributes.get("error.type") == (None if sink else "transport")
        assert span.status.is_ok == sink


def assert_graph(spans, incoming):
    expected = [
        (SpanKind.SERVER, "smithplates.http.server"),
        (SpanKind.INTERNAL, "smithplates.http.server"),
        (SpanKind.INTERNAL, "fixture"),
        (SpanKind.CLIENT, "smithplates.http.client"),
        (SpanKind.SERVER, "smithplates.http.server"),
        (SpanKind.INTERNAL, "smithplates.http.server"),
        (SpanKind.CLIENT, "smithplates.db"),
    ]
    assert len(spans) == len(expected)
    previous = incoming
    for index, (kind, scope) in enumerate(expected):
        span, = [s for s in spans if (s.parent.span_id if s.parent else None) == previous]
        assert (span.kind, span.instrumentation_scope.name) == (kind, scope)
        if span.parent:
            assert span.parent.is_remote == (index in (0, 4))
        if index == 2:
            assert span.name == "lookup"
        previous = span.context.span_id


@pytest.mark.parametrize("repository", ["sqlite", "postgres"] if VARIANT == "default" else ["sqlite"], indirect=True)
@pytest.mark.parametrize("mode", ["async", "sync"])
async def test_parallel_graph(repository, mode, telemetry):
    key = (await repository.create_record(ROW)).id
    if TRACES:
        standalone, = telemetry.spans()
        assert standalone.parent is None and standalone.instrumentation_scope.name == "smithplates.db"
    telemetry.exporter.clear()
    before = counters(telemetry)
    records = Records(repository)
    async with application(records, mode) as caller:
        responses = await asyncio.gather(*(
            lookup(caller, key, header) for header in (parent(1), parent(2), None, "private-invalid")
        ))
    assert all(r.status_code == 200 and r.json() == {"value": ROW} for r in responses)
    spans = telemetry.spans()
    if TRACES:
        ids = {s.context.trace_id for s in spans}
        assert len(ids) == 4 and {1, 2} <= ids
        for tid in ids:
            assert_graph([s for s in spans if s.context.trace_id == tid], tid + 100 if tid in (1, 2) else None)
    else:
        assert [s.name for s in spans] == ["lookup"] * 4
    delta = counters(telemetry) - before
    assert delta == ({
        (REQUESTS, "server"): 8, (REQUESTS, "client"): 4,
        (OPERATIONS, None): 4, ("smithplates.db.transaction.commits", None): 4,
    } if METRICS else {})
    assert_idle(telemetry)
    assert_private(telemetry)


@pytest.mark.parametrize("mode", ["async", "sync"])
async def test_unsampled_and_failures(repository, mode, telemetry):
    key = (await repository.create_record(ROW)).id
    telemetry.exporter.clear()
    before = counters(telemetry)
    records = Records(repository)
    async with application(records, mode) as caller:
        header = parent(7, sampled=False)
        assert (await lookup(caller, key, header)).status_code == 200
        assert (await lookup(caller, key, header, token="bad")).status_code == 401
        assert (await lookup(caller, "private-invalid", header)).status_code == 422
        assert (await lookup(caller, -2, header)).status_code == 500
        assert (await lookup(caller, -1, header)).status_code == 503
        assert (await lookup(caller, 9999, header)).status_code == 404
    if TRACES:
        assert not telemetry.spans()
        assert len(records.contexts) == 3
        assert all(c.trace_id == 7 and c.is_valid and not c.trace_flags.sampled for c in records.contexts)
        assert len({c.span_id for c in records.contexts}) == 3
    else:
        assert [s.name for s in telemetry.spans()] == ["lookup"] * 3
    delta = counters(telemetry) - before
    assert delta == ({
        (REQUESTS, "server"): 9, (REQUESTS, "client"): 3,
        (FAILURES + "auth", "server"): 1, (FAILURES + "validation", "server"): 1,
        (FAILURES + "server", "server"): 3, (FAILURES + "server", "client"): 1,
        (FAILURES + "client", "server"): 2, (FAILURES + "client", "client"): 1,
        (OPERATIONS, None): 2, ("smithplates.db.transaction.commits", None): 2,
    } if METRICS else {})
    assert_idle(telemetry)
    assert_private(telemetry)


@pytest.mark.parametrize("repository", ["sqlite", "postgres"] if VARIANT == "default" else ["sqlite"], indirect=True)
async def test_rollback(repository, telemetry):
    before = counters(telemetry)
    with pytest.raises((sqlite3.IntegrityError, psycopg.errors.NotNullViolation)):
        await repository.create_record(None)
    assert (await repository.read_record(1)) is None
    delta = counters(telemetry) - before
    assert delta["smithplates.db.transaction.rollbacks", None] == int(METRICS)
    assert delta["smithplates.db.errors", None] == int(METRICS)
    if TRACES:
        failed, recovered = telemetry.spans()
        assert failed.status.status_code == trace.StatusCode.ERROR
        assert failed.attributes["smithplates.db.transaction.rolled_back"]
        assert recovered.parent is None
    assert_private(telemetry)


async def test_outage_and_cancellation(telemetry):
    before = counters(telemetry)
    async with transport.AsyncClient(trust_env=False) as session:
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            url = f"http://127.0.0.1:{listener.getsockname()[1]}"
            client = RecordsApiClient(session, url)
            with pytest.raises(transport.ConnectError):
                await client.get_record(1)
            listener.listen()
            listener.setblocking(False)
            task = asyncio.create_task(client.get_record(2))
            loop = asyncio.get_running_loop()
            async with asyncio.timeout(5):
                peer, _ = await loop.sock_accept(listener)
                with peer:
                    assert await loop.sock_recv(peer, 4096)
                    task.cancel()
                    with pytest.raises(asyncio.CancelledError):
                        await task
    delta = counters(telemetry) - before
    assert delta == ({
        (REQUESTS, "client"): 2, (FAILURES + "transport", "client"): 1,
        (FAILURES + "cancelled", "client"): 1,
    } if METRICS else {})
    assert len(telemetry.spans()) == (2 if TRACES else 0)
    assert not trace.get_current_span().get_span_context().is_valid
    assert_private(telemetry)


async def test_websocket_auth(repository, telemetry, monkeypatch):
    class Provider:
        token = TOKEN
        calls = 0

        def resolve_auth(self, scheme_id):
            self.calls += 1
            return AuthCredential(scheme_id, self.token)

    async with application(Records(repository), "async") as caller:
        url = str(caller.base_url.copy_with(scheme="ws")).rstrip("/")
        anonymous = GatewayWebsocketClient(url)
        with pytest.raises(RuntimeError, match="No usable authentication credential"):
            await anonymous.connect_private_events("private-channel")
        assert not telemetry.spans()
        provider = Provider()
        client = GatewayWebsocketClient(url, auth_provider=provider)
        with monkeypatch.context() as legacy:
            legacy.setattr(websockets.version, "version", "16.0")
            with pytest.raises(RuntimeError, match="websockets>=17.4"):
                await client.connect_optional_events("private-channel")
            assert not telemetry.spans()
            async with await anonymous.connect_optional_events("private-channel"):
                pass
        assert provider.calls == 1
        async with await client.connect_item_events("private-channel"):
            assert provider.calls == 1
        for operation, expected in (
            (client.connect_private_events, PAYLOAD),
            (client.connect_optional_events, PAYLOAD),
            (anonymous.connect_optional_events, "anonymous"),
        ):
            async with await operation("private-channel") as connection:
                for _ in range(2):
                    await connection.send({"value": PAYLOAD})
                    assert (await connection.receive()).value == expected
        assert provider.calls == 3
        provider.token = "private-invalid"
        for operation in (client.connect_private_events, client.connect_optional_events):
            with pytest.raises(InvalidStatus) as denial:
                await operation("private-channel")
            assert denial.value.response.status_code == 403
        valid = ("Authorization", f"Bearer {TOKEN}")
        for path, headers in (("private", []), ("optional", [valid, valid]), ("optional", [("Authorization", TOKEN)])):
            with pytest.raises(InvalidStatus) as denial:
                await connect(f"{url}/{path}/private-channel", additional_headers=headers)
            assert denial.value.response.status_code == 403
    assert_private(telemetry)


async def test_websocket_reconnect(repository, telemetry):
    before = counters(telemetry)
    async with application(Records(repository), "async") as caller:
        client = GatewayWebsocketClient(str(caller.base_url.copy_with(scheme="ws")))
        for _ in range(2):
            async with await client.connect_item_events("private-channel") as connection:
                await connection.send({"value": PAYLOAD})
                assert (await connection.receive()).value == PAYLOAD
    if TRACES:
        spans = telemetry.spans()
        assert len(spans) == 4 and len({s.context.trace_id for s in spans}) == 2
        clients = {s.context.span_id for s in spans if s.kind == SpanKind.CLIENT}
        assert len(clients) == 2
        assert {s.parent.span_id for s in spans if s.kind == SpanKind.SERVER} == clients
    else:
        assert not telemetry.spans()
    delta = counters(telemetry) - before
    assert delta[WS + "messages", None] == (8 if METRICS else 0)
    assert_idle(telemetry, WS + "active_connections")
    assert_private(telemetry)
