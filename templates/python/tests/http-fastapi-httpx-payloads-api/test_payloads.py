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
from generated.example.transfer_api.client.files_client import FilesApiClient
from generated.example.transfer_api.client.files_sync_client import FilesApiClient as SyncFilesApiClient

BASE = "http://test"
RAW = b'\n{ "event-name" : "ready" }\n'
BINARY = b"\x00\xff\x80"


class Signatures:
    def __init__(self) -> None:
        self.verified: list[bytes] = []

    def sign(self, payload: bytes) -> str:
        return "v1+" + payload.hex() + "="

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
    configure_services(app, ApiServices(files_api=service), signature_verifier=signatures, max_body_bytes=64)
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
    configure_services(app, ApiServices(files_api=service))
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url=BASE) as transport:
        client = FilesApiClient(transport, BASE)
        with pytest.raises(ValueError, match="Missing payload signature"):
            await client.by_header(body=Notice.model_validate_json(RAW))
        response = await transport.post("/header", headers={"X-Signature": "opaque"}, content=RAW)
        assert response.status_code == 401
        service.by_header.assert_not_awaited()


async def test_raw_blobs(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    for send, handler, data in (
        (client.echo_json, service.echo_json, RAW),
        (client.echo_bytes, service.echo_bytes, BINARY),
    ):
        handler.return_value = data
        assert await send(body=data) == data
        handler.assert_awaited_once_with(body=data)
    service.echo_bytes.return_value = BINARY
    result = await http.post("/bytes", content=BINARY, headers={"Content-Type": "application/json"})
    assert result.content == BINARY
    service.echo_bytes.assert_awaited_with(body=BINARY)
    assert not signatures.verified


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
    assert (await http.post("/upload", content=b"")).status_code == 422
    assert (await http.post("/upload", content=b"x" * 65)).status_code == 413
    assert received == [BINARY, RAW]
    async with client.download() as chunks:
        assert b"".join([chunk async for chunk in chunks]) == BINARY + RAW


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
        if request.url.path == "/header":
            assert request.headers["X-Signature"] == signatures.sign(request.content)
            assert json.loads(request.content) == {"event-name": "ready"}
            return httpx.Response(200, json={"accepted": True})
        assert request.url.path == "/json"
        assert request.content == RAW
        return httpx.Response(200, content=RAW, headers={"Content-Type": "application/json"})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        assert client.by_header(body=Notice.model_validate_json(RAW)) == Receipt(accepted=True)
        assert client.echo_json(body=RAW) == RAW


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
