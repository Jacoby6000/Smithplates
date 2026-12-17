import json
from collections.abc import AsyncIterable, AsyncIterator, Iterator
from decimal import Decimal
from typing import Any, get_type_hints
from unittest.mock import AsyncMock, Mock
from urllib.parse import unquote

import httpx
import pytest
from fastapi import FastAPI
from generated.example.code import Code
from generated.example.failure import Failure
from generated.example.greeting import Greeting
from generated.example.notice import Notice
from generated.example.receipt import Receipt
from generated.example.store_input import StoreInput
from generated.example.transfer_api.apis import files_api, raw_api
from generated.example.transfer_api.apis.files_api_base import FilesApiServiceProtocol
from generated.example.transfer_api.app_factory import configure_services
from generated.example.transfer_api.app_services import ApiServices
from generated.example.transfer_api.client.client_registry import create_api_clients
from generated.example.transfer_api.client.files_client import FilesApiClient
from generated.example.transfer_api.client.files_sync_client import FilesApiClient as SyncFilesApiClient
from generated.example.transfer_api.client.sync_client_registry import create_sync_api_clients

BASE = "http://test"
RAW = b'\n{ "event-name" : "ready" }\n'
BINARY = b"\x00\xff\x80"
PROOF_KEY = 's"ig'
BODY_LIMIT = 128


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
        app, ApiServices(files_api=service, raw_api=service), signature_verifier=signatures, max_body_bytes=BODY_LIMIT
    )
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url=BASE) as transport:
        yield transport


async def test_bytes_operation(http: httpx.AsyncClient, service: AsyncMock) -> None:
    assert get_type_hints(FilesApiServiceProtocol.store)["return"] == bytes | Failure
    assert get_type_hints(FilesApiServiceProtocol.upload)["body"] == AsyncIterable[bytes]
    for client_type in (FilesApiClient, SyncFilesApiClient):
        assert get_type_hints(client_type.echo_bytes)["return"] is bytes
    service.bytes.return_value = Receipt(accepted=True)
    assert await FilesApiClient(http, BASE).bytes(body=BINARY) == Receipt(accepted=True)
    assert (await http.post("/bounded", content=b"x")).status_code == 422
    service.bytes.assert_awaited_once_with(body=BINARY)


async def test_signed_wire_bindings(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    notice = Notice.model_validate({"event-name": "café"})
    for send, handler in (
        (client.by_header, service.by_header),
        (client.by_query, service.by_query),
        (client.by_label, service.by_label),
    ):
        handler.return_value = notice if handler is service.by_label else Receipt(accepted=True)
        assert await send(body=notice) == handler.return_value
        payload = signatures.verified[-1]
        assert json.loads(payload) == {"event-name": "café"}
        args = handler.await_args.kwargs
        assert args["signature"] == signatures.sign(payload)
        assert isinstance(args["body"], Notice) and args["body"].name == "café"
    assert len(signatures.verified) == 3


async def test_mixed_document_echo(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    service.by_label.side_effect = lambda body, signature: body
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    raw = b'{"event-name":"ok","details":{"n":[null,1,1.25]},"groups":{"a":[{"x":2.5}]}}'
    notice = Notice.model_validate_json(raw)
    assert await client.by_label(body=notice) == notice
    assert signatures.verified == [raw]
    body = service.by_label.await_args.kwargs["body"]
    items = body.details["n"]
    assert items[0] is None and isinstance(items[1], int) and isinstance(items[2], float)
    assert isinstance(body.groups["a"][0]["x"], float)

    raw = b'{"event-name":"ok","details":1.25,"child":{"value":"x","amounts":[0.99999999999999999]}}'
    response = await http.post("/label/" + signatures.sign(raw), content=raw)
    assert response.status_code == 200 and response.json()["details"] == 1.25
    assert service.by_label.await_args.kwargs["body"].child.amounts == [Decimal("0.99999999999999999")]
    amount = Decimal("-1e400")
    notice = Notice.model_validate({"event-name": "ok", "child": {"value": "x", "amounts": [amount]}})
    assert await client.by_label(body=notice) == notice
    assert json.loads(signatures.verified[-1])["child"]["amounts"] == [str(amount)]


@pytest.mark.parametrize("defaults", ["implicit", "explicit", "edited"])
@pytest.mark.parametrize("collision", [False, True])
@pytest.mark.parametrize("forward", [False, True])
async def test_signed_nulls_and_defaults(
    http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures, defaults: str, collision: bool, forward: bool
) -> None:
    extras = {"names": ["old"], "memo": None} if collision else {"extra": None}
    entry: dict[str, object] = {"entry-data": None, **extras}
    if defaults == "explicit":
        entry.update({"entry-names": [], "note": None} if collision else {"version": 1, "entry-names": [], "pairs": {}})
    data: dict[str, object] = {"event-name": "ok", "entries": {"a": [entry]}}
    if not collision:
        data["details"] = None
    service.by_header.return_value = Receipt(accepted=True)
    if forward:
        raw = json.dumps(data, separators=(",", ":")).encode()
        response = await http.post("/header", content=raw, headers={"X-Signature": signatures.sign(raw)})
        assert response.status_code == 200
        body = service.by_header.await_args.kwargs["body"]
    else:
        body = Notice.model_validate(data)
    item = body.entries["a"][0]
    assert item.version == 1
    fields = item.model_fields_set.copy()
    assert item.model_extra == extras
    assert ("names" in fields) == (defaults == "explicit")
    assert ("memo" in fields) == ("note" in entry)
    if defaults == "edited":
        item.names.append("one")
        item.pairs["x"] = "y"
        entry.update({"entry-names": ["one"], "pairs": {"x": "y"}})

    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.by_header(body=body) == Receipt(accepted=True)
    assert json.loads(signatures.verified[-1]) == data
    received = service.by_header.await_args.kwargs["body"].entries["a"][0]
    assert received.names == item.names and received.pairs == item.pairs

    def handle(request: httpx.Request) -> httpx.Response:
        assert request.headers["X-Signature"] == signatures.sign(request.content)
        assert json.loads(request.content) == data
        return httpx.Response(200, json={"accepted": True})

    with httpx.Client(transport=httpx.MockTransport(handle)) as sync_http:
        sync_client = SyncFilesApiClient(sync_http, BASE, signature_signer=signatures)
        assert sync_client.by_header(body=body) == Receipt(accepted=True)
    assert body.entries["a"][0] is item and item.model_fields_set == fields
    assert item.model_extra == extras


async def test_forward_signed_extras(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    raw = (
        b'{"event-name":"ok","extra":{"price":1.25},'
        b'"child":{"value":"x","amounts":[0.99999999999999999],"extra":[2.5]}}'
    )
    service.by_header.return_value = Receipt(accepted=True)
    headers = {"X-Signature": signatures.sign(raw)}
    assert (await http.post("/header", content=raw, headers=headers)).status_code == 200
    body = service.by_header.await_args.kwargs["body"]
    assert body.child.amounts == [Decimal("0.99999999999999999")]
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.by_header(body=body) == Receipt(accepted=True)
    original, forwarded = signatures.verified
    assert original == raw
    data = json.loads(forwarded)
    assert data["extra"] == {"price": 1.25}
    assert data["child"]["extra"] == [2.5]
    assert data["child"]["amounts"] == ["0.99999999999999999"]


async def test_unicode_before_signing(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    data = {"event-name": "ok", "groups": {"😀": [{"😀": "😀"}]}, "extra": {"😀": "😀"}}
    raw = json.dumps(data, ensure_ascii=False).encode()
    service.by_header.return_value = Receipt(accepted=True)
    headers = {"X-Signature": signatures.sign(raw)}
    assert (await http.post("/header", content=raw, headers=headers)).status_code == 200
    forwarded = service.by_header.await_args.kwargs["body"]
    async_client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await async_client.by_header(body=forwarded) == Receipt(accepted=True)
    assert json.loads(signatures.verified[-1]) == data

    def handle(request: httpx.Request) -> httpx.Response:
        assert json.loads(request.content) == data
        assert request.headers["X-Signature"] == signatures.sign(request.content)
        return httpx.Response(200, json={"accepted": True})

    with httpx.Client(transport=httpx.MockTransport(handle)) as sync_http:
        client = SyncFilesApiClient(sync_http, BASE, signature_signer=signatures)
        assert client.by_header(body=forwarded) == Receipt(accepted=True)

    signer = Mock(spec=Signatures)
    transport = httpx.MockTransport(lambda _: pytest.fail("sent invalid Unicode"))
    bad = chr(0xD800)
    bodies = [
        Notice.model_validate({"event-name": "ok", "groups": {bad: [1]}}),
        Notice.model_validate({"event-name": "ok", "groups": {"a": [bad]}}),
        forwarded.model_copy(update={bad: 1}),
        forwarded.model_copy(update={"extra": [bad]}),
    ]
    async with httpx.AsyncClient(transport=transport) as async_http:
        for body in bodies:
            with pytest.raises(UnicodeEncodeError):
                await FilesApiClient(async_http, BASE, signature_signer=signer).by_header(body=body)
    with httpx.Client(transport=transport) as sync_http:
        for body in bodies:
            with pytest.raises(UnicodeEncodeError):
                SyncFilesApiClient(sync_http, BASE, signature_signer=signer).by_header(body=body)
    signer.sign.assert_not_called()


@pytest.mark.parametrize("number", [float("inf"), float("-inf"), float("nan")])
async def test_nonfinite_before_signing(number: float) -> None:
    signer = Mock(spec=Signatures)
    transport = httpx.MockTransport(lambda _: pytest.fail("sent non-finite JSON"))
    notice = Notice.model_validate({"event-name": "ok", "child": {"value": "x", "ratio": number}})
    groups = Notice.model_validate({"event-name": "ok", "groups": {"a": [{"x": number}]}})
    async with httpx.AsyncClient(transport=transport) as http:
        client = FilesApiClient(http, BASE, signature_signer=signer)
        for body in (notice, groups):
            with pytest.raises(ValueError, match="finite"):
                await client.by_label(body=body)
        with pytest.raises(ValueError, match="finite"):
            await client.signed_document(body={"x": [None, number]})
        with pytest.raises(ValueError, match="finite"):
            await client.signed_amount(body=Decimal(str(number)))
    with httpx.Client(transport=transport) as sync_http:
        sync_client = SyncFilesApiClient(sync_http, BASE, signature_signer=signer)
        for body in (notice, groups):
            with pytest.raises(ValueError, match="finite"):
                sync_client.by_label(body=body)
        with pytest.raises(ValueError, match="finite"):
            sync_client.signed_document(body={"x": [None, number]})
    signer.sign.assert_not_called()


@pytest.mark.parametrize(
    "field",
    [
        rb'"details":"\ud800"',
        rb'"event-name":"\ud800","event-name":"valid"',
        rb'"details":{"x":[["\udfff"]],"x":1}',
        rb'"details":{"\ud800":1},"details":{}',
        rb'"details":{"\udfff":1}',
        rb'"groups":{"a":[["\ud800"]]}',
        rb'"extra":{"\ud800":1}',
        rb'"child":{"value":"x","extra":["\ud800"]}',
        rb'"child":{"value":"\ud800"}',
        rb'"groups":{"\udfff":[1]}',
        rb'"\ud800":1',
    ],
)
async def test_invalid_signed_unicode(
    http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures, field: bytes
) -> None:
    raw = b'{"event-name":"ok",' + field + b"}"
    service.by_label.side_effect = lambda body, signature: body
    assert (await http.post("/label/wrong", content=raw)).status_code == 401
    response = await http.post("/label/" + signatures.sign(raw), content=raw)
    assert signatures.verified == [raw, raw]
    service.by_label.assert_not_awaited()
    assert response.status_code == 422


async def test_signed_unicode_pair(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    service.by_label.side_effect = lambda body, signature: body
    raw = (
        rb'{"event-name":"ok","child":{"value":"old","value":"\ud83d\ude00"},'
        rb'"groups":{"\ud83d\ude00":[{"\ud83d\ude00":"\ud83d\ude00"}]}}'
    )
    response = await http.post("/label/" + signatures.sign(raw), content=raw)
    assert signatures.verified == [raw]
    assert response.status_code == 200
    assert response.json()["child"]["value"] == "😀"
    assert response.json()["groups"] == {"😀": [{"😀": "😀"}]}


async def test_query_defaults(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    http.params = httpx.QueryParams({"lang": ["en", "fr"], PROOF_KEY: "stale"})
    service.by_query.return_value = Receipt(accepted=True)
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.by_query(body=Notice.model_validate_json(RAW)) == Receipt(accepted=True)
    (payload,) = signatures.verified
    assert service.by_query.await_args.kwargs["signature"] == signatures.sign(payload)
    assert http.params[PROOF_KEY] == "stale"


async def test_quoted_query_pairs(http: httpx.AsyncClient, service: AsyncMock) -> None:
    service.query_pairs.return_value = Receipt(accepted=True)
    client = FilesApiClient(http, BASE)
    assert await client.query_pairs(key="first", values=["a", "b"]) == Receipt(accepted=True)
    service.query_pairs.assert_awaited_once_with(key="first", values=["a", "b"])


async def test_single_segment_proof(signatures: Signatures) -> None:
    signatures.prefix = "a/"
    async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: pytest.fail("sent invalid proof"))) as http:
        client = FilesApiClient(http, BASE, signature_signer=signatures)
        with pytest.raises(ValueError, match="single path segment"):
            await client.by_label(body=Notice.model_validate_json(RAW))


async def test_upload_segments(http: httpx.AsyncClient, service: AsyncMock) -> None:
    async def chunks() -> AsyncIterator[bytes]:
        yield BINARY

    service.upload.return_value = Receipt(accepted=True)
    client = FilesApiClient(http, BASE)
    assert await client.upload(key="a/.../b", mode="explicit", body=chunks()) == Receipt(accepted=True)
    assert service.upload.await_args.kwargs["key"] == "a/.../b"

    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.path == "/upload/a/.../b"
        return httpx.Response(200, json={"accepted": True})

    transport = httpx.MockTransport(handle)
    async with httpx.AsyncClient(transport=transport) as async_http:
        with httpx.Client(transport=transport) as sync_http:
            sync_client = SyncFilesApiClient(sync_http, BASE)
            assert sync_client.upload(key="a/.../b", mode="explicit", body=[BINARY]) == Receipt(accepted=True)
            for key in ("a/./b", "a/../b"):
                with pytest.raises(ValueError, match="dot segment"):
                    sync_client.upload(key=key, mode="explicit", body=[BINARY])
                with pytest.raises(ValueError, match="dot segment"):
                    await FilesApiClient(async_http, BASE).upload(key=key, mode="explicit", body=chunks())


@pytest.mark.parametrize("proof", ["a/./b", "a/../b", "../b", "a/."])
async def test_greedy_dot_segments(signatures: Signatures, proof: str) -> None:
    async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: pytest.fail("sent invalid proof"))) as http:
        with pytest.raises(ValueError, match="dot segment"):
            await FilesApiClient(http, BASE).greedy(services=proof, body=BINARY)
        signatures.prefix = proof + "/"
        with pytest.raises(ValueError, match="dot segment"):
            await FilesApiClient(http, BASE, signature_signer=signatures).greedy(body=BINARY)


async def test_legacy_keyword(http: httpx.AsyncClient, service: AsyncMock) -> None:
    service.legacy.return_value = Receipt(accepted=True)
    assert await FilesApiClient(http, BASE).legacy(quote="original") == Receipt(accepted=True)
    service.legacy.assert_awaited_once_with(quote="original")


@pytest.mark.parametrize("prefix", ["", "/v1"])
def test_signed_openapi(prefix: str) -> None:
    app = FastAPI()
    app.include_router(files_api.router, prefix=prefix)
    app.include_router(raw_api.router, prefix=prefix)
    paths = {path.removeprefix(prefix): op for path, op in app.openapi()["paths"].items()}

    def resolve(schema: dict[str, Any]) -> dict[str, Any]:
        target = resource
        for key in unquote(schema["$ref"]).removeprefix("#/").split("/"):
            target = target[key.replace("~1", "/").replace("~0", "~")]
        assert isinstance(target, dict)
        return target

    assert "application/custom" in paths["/download"]["get"]["responses"]["200"]["content"]
    for path, location, name in (
        ("/header", "header", "X-Signature"),
        ("/query", "query", PROOF_KEY),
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
            resource = body["content"]["application/json"]["schema"]
            assert resource["$id"].startswith("urn:smithplates:example:")
            schema = resolve(resource)
            assert resolve(schema["properties"]["next"]["anyOf"][0]) is schema
            assert schema["required"] == ["event-name"]
            assert schema["properties"]["event-name"]["minLength"] == 2
            child = resolve(schema["properties"]["child"]["anyOf"][0])
            assert resolve(child["properties"]["child"]["anyOf"][0]) is child
            assert child["properties"]["value"]["type"] == "string"
            assert child["required"] == ["value"]
    assert paths["/upload/{key}"]["post"]["requestBody"]["required"]
    assert {p["name"] for p in paths["/store/{quote}"]["post"]["parameters"]} == {"quote", "mode", "X-Proof"}
    for path in ("/json", "/optional-upload", *(case[1] for case in SIGNED_DEFAULTS)):
        assert paths[path]["post"]["requestBody"]["required"] is False
    content = paths["/text"]["post"]["requestBody"]["content"]
    assert set(content) == {"application/json", "text/plain"}
    assert content["text/plain"]["schema"]["minLength"] == 2
    document = paths["/document"]["post"]["requestBody"]
    assert document["required"]
    schema = document["content"]["application/json"]["schema"]
    assert {key: value for key, value in schema.items() if key != "$id"} == {"not": {"type": "null"}}


async def test_signed_document(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    service.signed_document.return_value = Receipt(accepted=True)
    raw = b" \nnull "
    assert (await http.post("/document", content=raw, headers={"X-Proof": "bad"})).status_code == 401
    for body in (raw, b""):
        response = await http.post("/document", content=body, headers={"X-Proof": signatures.sign(body)})
        assert response.status_code == 422
        assert response.json()["detail"][0]["loc"] == ["body"]
    service.signed_document.assert_not_awaited()
    nested = {"items": [None, 1, 1.25]}
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.signed_document(body=nested) == Receipt(accepted=True)
    wire = b'{"items":[null,1,1.25]}'
    service.signed_document.assert_awaited_once_with(body=nested, proof=signatures.sign(wire))
    items = service.signed_document.await_args.kwargs["body"]["items"]
    assert isinstance(items[1], int) and isinstance(items[2], float)
    assert signatures.verified == [raw, raw, b"", wire]


@pytest.mark.parametrize("nested", [False, True])
@pytest.mark.parametrize(
    "token",
    [
        b"1.00000000000000001",
        b"NaN",
        b"Infinity",
        b"-Infinity",
        b"1e999999999999999999999",
        b"-1e400",
        b"\xff",
        b"0.99999999999999999",
    ],
)
async def test_signed_decimal(
    http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures, nested: bool, token: bytes
) -> None:
    path, header, handler = (
        ("/header", "X-Signature", service.by_header) if nested else ("/amount", "X-Proof", service.signed_amount)
    )
    handler.return_value = Receipt(accepted=True)
    raw = b'{"event-name":"ok","child":{"value":"x","amounts":[' + token + b"]}}" if nested else token
    assert (await http.post(path, content=raw, headers={header: "wrong"})).status_code == 401
    response = await http.post(path, content=raw, headers={header: signatures.sign(raw)})
    assert signatures.verified == [raw, raw]
    if token in (b"0.99999999999999999", b"-1e400"):
        assert response.status_code == 200
        body = handler.await_args.kwargs["body"]
        assert (body.child.amounts[0] if nested else body) == Decimal(token.decode())
    else:
        assert response.status_code == 422
        assert response.json()["detail"][0]["loc"][0] == "body"
        handler.assert_not_awaited()


@pytest.mark.parametrize("token", [b"NaN", b"Infinity", b"-Infinity", b"1e400", b"-1e400"])
async def test_signed_json_constants(
    http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures, token: bytes
) -> None:
    service.signed_ratio.return_value = service.signed_document.return_value = Receipt(accepted=True)
    for path, raw in (("/ratio", token), ("/document", token), ("/document", b'{"items":[' + token + b"]}")):
        assert (await http.post(path, content=raw, headers={"X-Proof": "bad"})).status_code == 401
        response = await http.post(path, content=raw, headers={"X-Proof": signatures.sign(raw)})
        assert signatures.verified[-2:] == [raw, raw]
        assert response.status_code == 422
        assert response.json()["detail"][0]["loc"] == ["body"]
    service.signed_ratio.assert_not_awaited()
    service.signed_document.assert_not_awaited()
    quoted = b'{"items":["' + token + b'"]}'
    proof = signatures.sign(quoted)
    assert (await http.post("/document", content=quoted, headers={"X-Proof": proof})).status_code == 200
    service.signed_document.assert_awaited_once_with(body={"items": [token.decode()]}, proof=proof)


@pytest.mark.parametrize(
    "member",
    [
        b'"details":1e400',
        b'"groups":{"a":[{"x":-1e400}]}',
        b'"child":{"value":"x","ratio":1e400}',
        b'"child":{"value":"x","extra":[1e400]}',
    ],
)
async def test_mixed_overflow(
    http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures, member: bytes
) -> None:
    raw = b'{"event-name":"ok",' + member + b"}"
    assert (await http.post("/label/wrong", content=raw)).status_code == 401
    response = await http.post("/label/" + signatures.sign(raw), content=raw)
    assert signatures.verified == [raw, raw]
    assert response.status_code == 422
    service.by_label.assert_not_awaited()


async def test_signed_text(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    service.signed_text.return_value = Receipt(accepted=True)
    for media, raw, expected in (
        ("text/plain; charset=utf-8", "café".encode(), "café"),
        ("TEXT/PLAIN", b'"sku"', '"sku"'),
        ("text/plain", b"NaN", "NaN"),
        ("application/json", b'"sku"', "sku"),
    ):
        proof = signatures.sign(raw)
        response = await http.post("/text", content=raw, headers={"Content-Type": media, "X-Proof": proof})
        assert response.status_code == 200
        assert signatures.verified[-1] == raw
        service.signed_text.assert_awaited_with(body=expected, proof=proof)
    for raw in (b"", b"x", b"\xff\xff"):
        headers = {"Content-Type": "text/plain", "X-Proof": signatures.sign(raw)}
        assert (await http.post("/text", content=raw, headers=headers)).status_code == 422
        assert signatures.verified[-1] == raw
    assert service.signed_text.await_count == 4


SIGNED_DEFAULTS = [
    ("signed_text", "/text", "hello", "bye", b'"bye"'),
    ("signed_greeting", "/greeting", Greeting.HELLO, Greeting.BYE, b'"bye"'),
    ("signed_code", "/code", Code.ZERO, Code.ONE, b"1"),
    ("signed_flag", "/flag", False, True, b"true"),
    ("signed_count", "/count", 0, 1, b"1"),
    ("signed_ratio", "/ratio", 0.0, 1.5, b"1.5"),
    ("signed_names", "/names", [], ["a"], b'["a"]'),
    ("signed_pairs", "/pairs", {}, {"a": "b"}, b'{"a":"b"}'),
]


@pytest.mark.parametrize(("method", "path", "default", "value", "raw"), SIGNED_DEFAULTS)
async def test_signed_default(
    http: httpx.AsyncClient,
    service: AsyncMock,
    signatures: Signatures,
    method: str,
    path: str,
    default: object,
    value: object,
    raw: bytes,
) -> None:
    handler = getattr(service, method)
    handler.return_value = Receipt(accepted=True)
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    send = getattr(client, method)
    for body, expected, wire in ((None, default, b""), (value, value, raw)):
        assert await send(body=body) == Receipt(accepted=True)
        handler.assert_awaited_with(body=expected, proof=signatures.sign(wire))
        assert isinstance(handler.await_args.kwargs["body"], type(expected))
    for invalid in (b"null", b'""'):
        headers = {"Content-Type": "application/json", "X-Proof": signatures.sign(invalid)}
        assert (await http.post(path, content=invalid, headers=headers)).status_code == 422
    assert signatures.verified == [b"", raw, b"null", b'""']
    assert handler.await_count == 2


@pytest.mark.parametrize(("method", "path", "default", "value", "raw"), SIGNED_DEFAULTS)
def test_sync_signed_default(
    signatures: Signatures,
    method: str,
    path: str,
    default: object,
    value: object,
    raw: bytes,
) -> None:
    payloads: list[bytes] = []

    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.path == path
        payloads.append(request.content)
        assert request.headers["X-Proof"] == signatures.sign(request.content)
        return httpx.Response(200, json={"accepted": True})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        send = getattr(client, method)
        for body in (None, value, default):
            assert send(body=body) == Receipt(accepted=True)
        assert payloads == [b"", raw, json.dumps(default).encode()]
        if method == "signed_text":
            assert client.signed_text(body="") == Receipt(accepted=True)
            assert payloads[-1] == b'""'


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
    for body in (invalid, b'{"name":"ready"}', b'{"event-name":"x"}'):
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
    assert (await http.post("/query", params={PROOF_KEY: [sig, sig]}, content=RAW)).status_code == 401
    assert (await http.post("/header", content=RAW)).status_code == 401

    async def oversized() -> AsyncIterator[bytes]:
        yield b"a" * BODY_LIMIT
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
    assert await clients.files_client.echo_bytes(self_=BINARY) == BINARY
    service.echo_bytes.assert_awaited_once_with(self_=BINARY)
    result = await http.post("/bytes", content=BINARY, headers={"Content-Type": "application/json"})
    assert result.content == BINARY
    assert result.headers["X-Version"] == "1"
    assert result.headers.get_list("Content-Type") == ["application/octet-stream"]
    service.echo_bytes.assert_awaited_with(self_=BINARY)
    assert not signatures.verified


async def test_optional_blobs(http: httpx.AsyncClient, service: AsyncMock) -> None:
    http.headers["Content-Type"] = "application/json"
    clients = create_api_clients(http, base_url=BASE)
    service.echo_json.return_value = RAW
    service.optional_upload.return_value = Receipt(accepted=True)
    assert await clients.raw_client.echo_json(request_url=None) == RAW
    service.echo_json.assert_awaited_once_with(request_url=None)
    assert await clients.files_client.optional_upload(body=None) == Receipt(accepted=True)
    service.optional_upload.assert_awaited_once_with(body=None)
    assert http.headers["Content-Type"] == "application/json"

    async def consume_empty(body: AsyncIterator[bytes]) -> Receipt:
        assert [chunk async for chunk in body] == []
        return Receipt(accepted=True)

    service.optional_upload.side_effect = consume_empty
    assert (await http.post("/optional-upload", content=b"")).status_code == 200
    assert (await http.post("/optional-upload", content=b"x" * 65)).status_code == 413
    with pytest.raises(httpx.HTTPStatusError) as error:
        await clients.raw_client.echo_json(request_url=b"")
    assert error.value.response.status_code == 422
    service.echo_json.assert_awaited_once()


async def test_runtime_names(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    http.params = httpx.QueryParams({"mode": "default", "lang": ["en", "fr"]})
    fields = {"quote": "a/b", "urlencode": "a+b", "str": signatures.sign(BINARY), "bytes": BINARY}
    assert StoreInput.model_validate(fields).model_dump(by_alias=True) == fields
    service.store.return_value = BINARY
    client = FilesApiClient(http, BASE, signature_signer=signatures)
    assert await client.store(quote_="a/b", urlencode_="a+b", bytes_=BINARY) == BINARY
    service.store.assert_awaited_once_with(quote_="a/b", urlencode_="a+b", str_=signatures.sign(BINARY), bytes_=BINARY)


async def test_unmodeled_errors(http: httpx.AsyncClient, service: AsyncMock) -> None:
    client = FilesApiClient(http, BASE)
    with pytest.raises(httpx.HTTPStatusError) as error:
        await client.by_header(body=Notice.model_validate_json(RAW), signature="wrong")
    assert error.value.response.status_code == 401
    service.by_header.assert_not_awaited()

    async def consume(key: str, mode: str, body: AsyncIterator[bytes]) -> Receipt:
        async for _ in body:
            pytest.fail("invalid chunk reached handler")
        pytest.fail("invalid stream accepted")

    async def chunks(data: bytes) -> AsyncIterator[bytes]:
        yield data

    service.upload.side_effect = consume
    for data, status in ((b"", 422), (b"x" * 65, 413)):
        with pytest.raises(httpx.HTTPStatusError) as error:
            await client.upload(key="file", mode="explicit", body=chunks(data))
        assert error.value.response.status_code == status


def test_sync_errors() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/header":
            return httpx.Response(401)
        return httpx.Response(409, json={"message": "conflict"})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        client = SyncFilesApiClient(http, BASE)
        with pytest.raises(httpx.HTTPStatusError) as error:
            client.by_header(body=Notice.model_validate_json(RAW), signature="wrong")
        assert error.value.response.status_code == 401
        result = client.store(quote_="file", urlencode_="explicit", str_="proof", bytes_=BINARY)
        assert result == Failure(message="conflict")


async def test_async_streams(http: httpx.AsyncClient, service: AsyncMock, signatures: Signatures) -> None:
    http.params = httpx.QueryParams({"lang": ["en", "fr"], "format": "default"})
    received: list[bytes] = []

    async def consume(key: str, mode: str, body: AsyncIterator[bytes]) -> Receipt:
        assert key == "a/b"
        assert mode == "explicit"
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
    assert await client.upload(key="a/b", mode="explicit", body=upload()) == Receipt(accepted=True)
    assert b"".join(received) == BINARY + RAW
    headers = {"Content-Type": "application/octet-stream"}
    params = {"mode": "explicit"}
    assert (await http.post("/upload/a/b", params=params, headers=headers, content=b"")).status_code == 422
    assert (await http.post("/upload/a/b", params=params, content=b"x" * 65)).status_code == 413
    assert received == [BINARY, RAW]
    assert (await http.post("/upload/a/b", params=params, content=BINARY)).status_code == 200
    assert received == [BINARY, RAW, BINARY]
    async with client.download(formats=["png", "a+b"]) as chunks:
        assert b"".join([chunk async for chunk in chunks]) == BINARY + RAW
    service.download.assert_awaited_once_with(formats=["png", "a+b"])
    for formats, expected in (([], None), (None, ["default"])):
        service.download.return_value = download()
        async with client.download(formats=formats) as chunks:
            assert b"".join([chunk async for chunk in chunks]) == BINARY + RAW
        service.download.assert_awaited_with(formats=expected)
    service.download.return_value = download()
    assert (await http.get("/download")).headers.get_list("Content-Type") == ["application/custom"]


async def test_async_download_closes_early(signatures: Signatures) -> None:
    async def download() -> AsyncIterator[bytes]:
        yield BINARY
        pytest.fail("buffered download")

    response = httpx.Response(200, content=download())
    async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: response)) as http:
        client = FilesApiClient(http, BASE, signature_signer=signatures)
        async with client.download(formats=None) as chunks:
            assert await anext(chunks) == BINARY
        assert response.is_closed


def test_required_receipt_rejects_unmodeled_no_content() -> None:
    with httpx.Client(transport=httpx.MockTransport(lambda _: httpx.Response(204))) as http:
        client = SyncFilesApiClient(http, BASE)
        with pytest.raises(KeyError, match="status 204"):
            client.by_query(body=Notice.model_validate_json(RAW), signature="proof")


def test_sync_quoted_query_pairs() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.params.get_list('a"b') == ["first"]
        assert request.url.params.get_list('c"d') == ["a", "b"]
        return httpx.Response(200, json={"accepted": True})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        client = SyncFilesApiClient(http, BASE)
        assert client.query_pairs(key="first", values=["a", "b"]) == Receipt(accepted=True)


def test_sync_query_defaults_and_labels() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.path == "/query"
        assert request.url.params.get_list("lang") == ["en", "fr"]
        assert request.url.params.get_list(PROOF_KEY) == ["a+b%2F="]
        return httpx.Response(200, json={"accepted": True})

    defaults = httpx.QueryParams({"lang": ["en", "fr"], PROOF_KEY: "stale"})
    with httpx.Client(transport=httpx.MockTransport(handle), params=defaults) as http:
        client = SyncFilesApiClient(http, BASE)
        body = Notice.model_validate_json(RAW)
        assert client.by_query(body=body, signature="a+b%2F=") == Receipt(accepted=True)
        with pytest.raises(ValueError, match="single path segment"):
            client.by_label(body=body, signature="a/b=")
        for proof in (".", ".."):
            with pytest.raises(ValueError, match="dot segment"):
                client.by_label(body=body, signature=proof)


def test_sync_empty_query_override() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.params.get_list("lang") == ["en", "fr"]
        assert "format" not in request.url.params
        return httpx.Response(200, content=BINARY)

    defaults = httpx.QueryParams({"lang": ["en", "fr"], "format": "old"})
    with (
        httpx.Client(transport=httpx.MockTransport(handle), params=defaults) as http,
        SyncFilesApiClient(http, BASE).download(formats=[]) as chunks,
    ):
        assert b"".join(chunks) == BINARY


def test_sync_greedy_proofs(signatures: Signatures) -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert request.url.path == "/greedy/a/.../b"
        return httpx.Response(200, json={"accepted": True})

    with httpx.Client(transport=httpx.MockTransport(handle)) as http:
        client = SyncFilesApiClient(http, BASE)
        assert client.greedy(services="a/.../b", body=BINARY) == Receipt(accepted=True)
        for proof in ("a/./b", "a/../b", "./b", "a/.."):
            with pytest.raises(ValueError, match="dot segment"):
                client.greedy(services=proof, body=BINARY)
            signatures.prefix = proof + "/"
            with pytest.raises(ValueError, match="dot segment"):
                SyncFilesApiClient(http, BASE, signature_signer=signatures).greedy(body=BINARY)


def test_sync_payloads(signatures: Signatures) -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/legacy":
            assert request.headers["X-Quote"] == "original"
            return httpx.Response(200, json={"accepted": True})
        if request.url.path == "/store/a/b":
            assert request.url.params.get_list("mode") == ["a+b"]
            assert request.url.params.get_list("lang") == ["en", "fr"]
            assert request.headers["X-Proof"] == signatures.sign(BINARY)
            return httpx.Response(200, content=request.content)
        if request.url.path == "/bytes":
            assert request.content == BINARY
            return httpx.Response(200, content=BINARY)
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

    defaults = httpx.QueryParams({"mode": "default", "lang": ["en", "fr"]})
    with httpx.Client(transport=httpx.MockTransport(handle), params=defaults) as http:
        clients = create_sync_api_clients(http, base_url=BASE, signature_signer=signatures)
        assert clients.files_client.legacy(quote="original") == Receipt(accepted=True)
        assert clients.files_client.store(quote_="a/b", urlencode_="a+b", bytes_=BINARY) == BINARY
        assert clients.files_client.by_header(body=Notice.model_validate_json(RAW)) == Receipt(accepted=True)
        assert clients.raw_client.echo_json(request_url=RAW) == RAW
        assert clients.files_client.echo_bytes(self_=BINARY) == BINARY
        assert clients.files_client.signed_bytes(services=BINARY) == Receipt(accepted=True)


def test_sync_optional_blobs() -> None:
    def handle(request: httpx.Request) -> httpx.Response:
        assert "content-type" not in request.headers
        assert not request.content
        if request.url.path == "/optional-upload":
            return httpx.Response(200, json={"accepted": True})
        return httpx.Response(200, content=RAW)

    with httpx.Client(transport=httpx.MockTransport(handle), headers={"Content-Type": "text/plain"}) as http:
        clients = create_sync_api_clients(http, base_url=BASE)
        assert clients.raw_client.echo_json(request_url=None) == RAW
        assert clients.files_client.optional_upload(body=None) == Receipt(accepted=True)
        assert http.headers["Content-Type"] == "text/plain"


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
            assert request.url.params.get_list("lang") == ["en", "fr"]
            if request.url.path == "/upload/a/b":
                assert request.url.params.get_list("mode") == ["explicit"]
                assert isinstance(request.stream, httpx.SyncByteStream)
                received.extend(request.stream)
                return httpx.Response(200, json={"accepted": True})
            assert request.url.path == "/download"
            assert request.url.params.get_list("format") == ["png", "a+b"]
            return response

    defaults = httpx.QueryParams({"lang": ["en", "fr"], "mode": "old", "format": "old"})
    with httpx.Client(transport=Transport(), params=defaults) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        assert client.upload(key="a/b", mode="explicit", body=upload()) == Receipt(accepted=True)
        assert received == [BINARY, RAW]
        with client.download(formats=["png", "a+b"]) as chunks:
            assert next(chunks) == BINARY
        assert response.is_closed


def error_chunks(oversized: bool) -> Iterator[bytes]:
    yield b'{"detail":'
    if oversized:
        yield b"x" * (1024 * 1024)
        pytest.fail("read beyond the error body limit")
    yield b'"temporary"}'


def check_error(error: httpx.HTTPStatusError, oversized: bool) -> None:
    assert error.response.status_code == 503
    assert error.response.headers["retry-after"] == "10"
    assert error.request.url.path == "/download"
    if oversized:
        assert error.response.content == b'{"detail":' + b"x" * (1024 * 1024 - 10)
    else:
        assert error.response.json() == {"detail": "temporary"}


@pytest.mark.parametrize("oversized", [False, True])
def test_download_error(signatures: Signatures, oversized: bool) -> None:
    response = httpx.Response(503, content=error_chunks(oversized), headers={"Retry-After": "10"})
    with httpx.Client(transport=httpx.MockTransport(lambda _: response)) as http:
        client = SyncFilesApiClient(http, BASE, signature_signer=signatures)
        with pytest.raises(httpx.HTTPStatusError) as error, client.download(formats=None):
            pytest.fail("exposed error response as a download")
        assert response.is_closed
        check_error(error.value, oversized)


@pytest.mark.parametrize("oversized", [False, True])
async def test_async_download_error(signatures: Signatures, oversized: bool) -> None:
    async def stream() -> AsyncIterator[bytes]:
        for chunk in error_chunks(oversized):
            yield chunk

    response = httpx.Response(503, content=stream(), headers={"Retry-After": "10"})
    async with httpx.AsyncClient(transport=httpx.MockTransport(lambda _: response)) as http:
        client = FilesApiClient(http, BASE, signature_signer=signatures)
        with pytest.raises(httpx.HTTPStatusError) as error:
            async with client.download(formats=None):
                pytest.fail("exposed error response as a download")
        assert response.is_closed
        check_error(error.value, oversized)
