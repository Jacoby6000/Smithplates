import json
from collections.abc import AsyncIterator, Iterator
from unittest.mock import AsyncMock

import httpx
import pytest
from fastapi import FastAPI
from generated.example.notice import Notice
from generated.example.receipt import Receipt
from generated.example.transfer_api.app_factory import configure_services
from generated.example.transfer_api.app_services import ApiServices
from generated.example.transfer_api.client.client_registry import create_api_clients
from generated.example.transfer_api.client.files_client import FilesApiClient
from generated.example.transfer_api.client.files_sync_client import FilesApiClient as SyncFilesApiClient
from generated.example.transfer_api.client.sync_client_registry import create_sync_api_clients

BASE = "http://test"
RAW = b'\n{ "event-name" : "ready" }\n'
BINARY = b"\x00\xff\x80"


class Signatures:
    def __init__(self) -> None:
        self.verified: list[bytes] = []
        self.prefix = "v1+"

    def sign(self, payload: bytes) -> str:
        return self.prefix + payload.hex() + "="

    async def verify(self, signature: str, payload: bytes) -> bool:
        self.verified.append(payload)
        return signature == self.sign(payload)


@pytest.fixture
def service() -> AsyncMock:
    return AsyncMock()


@pytest.fixture
def signatures() -> Signatures:
    return Signatures()


@pytest.fixture
async def http(service: AsyncMock, signatures: Signatures) -> AsyncIterator[httpx.AsyncClient]:
    app = FastAPI()
    configure_services(
        app, ApiServices(files_api=service, raw_api=service), signature_verifier=signatures, max_body_bytes=64
    )
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url=BASE) as transport:
        yield transport


async def test_signed_wire_bindings(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    notice = Notice.model_validate({"event-name": "café"})
    for send, handler in (
        (client.by_header, service.by_header),
        (client.by_query, service.by_query),
        (client.by_label, service.by_label),
    ):
        handler.return_value = Receipt(accepted=True)
        assert await send(body=notice) == handler.return_value
        payload = signatures.verified[-1]
        assert json.loads(payload) == {"event-name": "café"}
        args = handler.await_args.kwargs
        assert args["signature"] == signatures.sign(payload)
        assert isinstance(args["body"], Notice) and args["body"].name == "café"
    assert len(signatures.verified) == 3


async def test_signed_openapi(http: httpx.AsyncClient) -> None:
    paths = (await http.get("/openapi.json")).json()["paths"]
    assert "application/custom" in paths["/download"]["get"]["responses"]["200"]["content"]
    for path, location, name in (
        ("/header", "header", "X-Signature"),
        ("/query", "query", "sig"),
        ("/label/{signature}", "path", "signature"),
        ("/greedy/{services}", "path", "services"),
    ):
        operation = paths[path]["post"]
        (parameter,) = operation["parameters"]
        assert parameter["in"] == location and parameter["name"] == name
        assert parameter["required"] and parameter["schema"]["type"] == "string"
        if path == "/header":
            assert parameter["schema"]["minLength"] == 5
        body = operation["requestBody"]
        assert body["required"]
        if path.startswith("/greedy"):
            assert body["content"]["application/octet-stream"]["schema"]["format"] == "binary"
        else:
            schema = body["content"]["application/json"]["schema"]
            assert schema["required"] == ["event-name"]
            assert schema["properties"]["event-name"]["minLength"] == 2
            child = schema["properties"]["child"]["anyOf"][0]
            assert child["properties"]["value"]["type"] == "string"
            assert child["required"] == ["value"]
    for path in ("/json", "/upload"):
        assert paths[path]["post"]["requestBody"]["required"] is False


async def test_signature_constraint(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    proof = signatures.sign(b"")
    assert len(proof) == 4
    assert (await http.post("/header", headers={"X-Signature": proof}, content=b"")).status_code == 401
    assert signatures.verified == [b""]
    service.by_header.assert_not_awaited()


async def test_wire_names(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    service.signed_bytes.return_value = service.greedy.return_value = Receipt(accepted=True)
    assert await client.signed_bytes(services=BINARY) == Receipt(accepted=True)
    service.signed_bytes.assert_awaited_once_with(headers=signatures.sign(BINARY), services=BINARY)

    signatures.prefix = "a/"
    assert await client.greedy(body=BINARY) == Receipt(accepted=True)
    service.greedy.assert_awaited_once_with(services=signatures.sign(BINARY), body=BINARY)


async def test_verify_before_parse(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    headers = {"Content-Type": "application/json", "X-Signature": "wrong"}
    invalid = b"{"
    rejected = await http.post("/header", headers=headers, content=invalid)
    assert rejected.status_code == 401
    assert signatures.verified == [invalid]
    for body in (invalid, b'{"name":"ready"}', b'{"event-name":"x"}', b'{"event-name":"ok","extra":1}'):
        headers["X-Signature"] = signatures.sign(body)
        assert (await http.post("/header", headers=headers, content=body)).status_code == 422
        assert signatures.verified[-1] == body
    service.by_header.assert_not_awaited()
    service.by_header.return_value = Receipt(accepted=True)
    headers["X-Signature"] = signatures.sign(RAW)
    assert (await http.post("/header", headers=headers, content=RAW)).status_code == 200
    assert signatures.verified[-1] == RAW


async def test_ambiguous_or_oversize(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    sig = signatures.sign(RAW)
    headers = [("X-Signature", sig), ("x-signature", sig)]
    assert (await http.post("/header", headers=headers, content=RAW)).status_code == 401
    assert (await http.post("/query", params={"sig": [sig, sig]}, content=RAW)).status_code == 401
    assert (await http.post("/header", content=RAW)).status_code == 401

    async def oversized() -> AsyncIterator[bytes]:
        yield b"a" * 64
        yield b"b"
        pytest.fail("read past the body limit")

    response = await http.post("/header", headers={"X-Signature": sig}, content=oversized())
    assert response.status_code == 413
    assert not signatures.verified
    service.by_header.assert_not_awaited()
    service.by_query.assert_not_awaited()


async def test_missing_signature_configuration(service: AsyncMock) -> None:
    app = FastAPI()
    configure_services(app, ApiServices(files_api=service, raw_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url=BASE) as transport:
        client = FilesApiClient(transport, BASE)
        with pytest.raises(ValueError, match="Missing payload signature"):
            await client.by_header(body=Notice.model_validate_json(RAW))
        response = await transport.post("/header", headers={"X-Signature": "opaque"}, content=RAW)
        assert response.status_code == 401
        service.by_header.assert_not_awaited()


async def test_raw_blobs(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    clients = create_api_clients(http, base_url=BASE, signature_signer=signatures)
    service.echo_json.return_value = RAW
    assert await clients.raw_client.echo_json(request_url=RAW) == RAW
    service.echo_json.assert_awaited_once_with(request_url=RAW)
    service.echo_bytes.return_value = BINARY
    assert await clients.files_client.echo_bytes(body=BINARY) == BINARY
    service.echo_bytes.assert_awaited_once_with(body=BINARY)
    result = await http.post("/bytes", content=BINARY, headers={"Content-Type": "application/json"})
    assert result.content == BINARY
    assert result.headers["X-Version"] == "1"
    service.echo_bytes.assert_awaited_with(body=BINARY)
    assert not signatures.verified


async def test_optional_blobs(http: httpx.AsyncClient, service: AsyncMock) -> None:
    clients = create_api_clients(http, base_url=BASE)
    service.echo_json.return_value = RAW
    service.upload.return_value = Receipt(accepted=True)
    assert await clients.raw_client.echo_json(request_url=None) == RAW
    service.echo_json.assert_awaited_once_with(request_url=None)
    assert await clients.files_client.upload(body=None) == Receipt(accepted=True)
    service.upload.assert_awaited_once_with(body=None)
    with pytest.raises(httpx.HTTPStatusError) as error:
        await clients.raw_client.echo_json(request_url=b"")
    assert error.value.response.status_code == 422
    service.echo_json.assert_awaited_once()


async def test_async_streams(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    received: list[bytes] = []

    async def consume(body: AsyncIterator[bytes]) -> Receipt:
        async for chunk in body:
            received.append(chunk)
        return Receipt(accepted=True)

    async def upload() -> AsyncIterator[bytes]:
        yield BINARY
        assert received == [BINARY]
        yield RAW

    async def download() -> AsyncIterator[bytes]:
        yield BINARY
        yield RAW

    service.upload.side_effect = consume
    service.download.return_value = download()
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.upload(body=upload()) == Receipt(accepted=True)
    assert b"".join(received) == BINARY + RAW
    headers = {"Content-Type": "application/octet-stream"}
    assert (await http.post("/upload", headers=headers, content=b"")).status_code == 422
    assert (await http.post("/upload", content=b"x" * 65)).status_code == 413
    assert received == [BINARY, RAW]
    assert (await http.post("/upload", content=BINARY)).status_code == 200
    assert received == [BINARY, RAW, BINARY]
    async with client.download() as chunks:
        assert b"".join([chunk async for chunk in chunks]) == BINARY + RAW
    service.download.return_value = download()
    assert (await http.get("/download")).headers.get_list("Content-Type") == ["application/custom"]


async def test_async_download_closes_early(signatures: Signatures) -> None:
    async def download() -> AsyncIterator[bytes]:
        yield BINARY
        pytest.fail("buffered download")

    response = httpx.Response(200, content=download())
    async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: response)) as http:
        client = FilesApiClient(http, BASE, signature_signer=signatures)
        async with client.download() as chunks:
            assert await anext(chunks) == BINARY
        assert response.is_closed


def test_sync_payloads(signatures: Signatures) -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/signed":
            assert request.headers["X-Proof"] == signatures.sign(BINARY)
            assert request.content == BINARY
            return httpx.Response(200, json={"accepted": True})
        if request.url.path == "/header":
            assert request.headers["X-Signature"] == signatures.sign(request.content)
            assert json.loads(request.content) == {"event-name": "ready"}
            return httpx.Response(200, json={"accepted": True})
        assert request.url.path == "/json"
        assert request.content == RAW
        return httpx.Response(200, content=RAW, headers={"Content-Type": "application/json"})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        clients = create_sync_api_clients(http, base_url=BASE, signature_signer=signatures)
        assert clients.files_client.by_header(body=Notice.model_validate_json(RAW)) == Receipt(accepted=True)
        assert clients.raw_client.echo_json(request_url=RAW) == RAW
        assert clients.files_client.signed_bytes(services=BINARY) == Receipt(accepted=True)


def test_sync_optional_blobs() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert "content-type" not in request.headers
        assert not request.content
        if request.url.path == "/upload":
            return httpx.Response(200, json={"accepted": True})
        return httpx.Response(200, content=RAW)

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        clients = create_sync_api_clients(http, base_url=BASE)
        assert clients.raw_client.echo_json(request_url=None) == RAW
        assert clients.files_client.upload(body=None) == Receipt(accepted=True)


def test_sync_streams(signatures: Signatures) -> None:
    received: list[bytes] = []

    def upload() -> Iterator[bytes]:
        yield BINARY
        assert received == [BINARY]
        yield RAW

    def download() -> Iterator[bytes]:
        yield BINARY
        pytest.fail("buffered download")

    response = httpx.Response(200, content=download())

    class Transport(httpx.BaseTransport):
        def handle_request(self, request: httpx.Request) -> httpx.Response:
            if request.url.path == "/upload":
                assert isinstance(request.stream, httpx.SyncByteStream)
                received.extend(request.stream)
                return httpx.Response(200, json={"accepted": True})
            assert request.url.path == "/download"
            return response

    with httpx.Client(transport=Transport()) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        assert client.upload(body=upload()) == Receipt(accepted=True)
        assert received == [BINARY, RAW]
        with client.download() as chunks:
            assert next(chunks) == BINARY
        assert response.is_closed


def test_download_error(signatures: Signatures) -> None:
    response = httpx.Response(503, content=b"unavailable")
    with httpx.Client(transport=httpx.MockTransport(lambda _: response)) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        with pytest.raises(httpx.HTTPStatusError), client.download():
            pytest.fail("exposed error response as a download")
