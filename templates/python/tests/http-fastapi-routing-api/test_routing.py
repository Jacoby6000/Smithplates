from pathlib import Path

import httpx
from fastapi import FastAPI, Response
from fastapi.responses import FileResponse, StreamingResponse
from generated.example.metadata import Metadata
from generated.example.resources_api.app_factory import configure_services
from generated.example.resources_api.app_services import ApiServices


class Files:
    def __init__(self, result: bytes | Response) -> None:
        self.result = result

    async def download(self) -> bytes | Response:
        return self.result

    async def read_stream(self) -> StreamingResponse:
        return StreamingResponse(iter([b"first", b"second"]), status_code=202, headers={"X-Stream": "yes"})


class Catalog:
    def __init__(self, result: Metadata | Response) -> None:
        self.result = result

    async def describe(self) -> Metadata | Response:
        return self.result


def client(services: ApiServices) -> httpx.AsyncClient:
    app = FastAPI()
    configure_services(app, services)
    return httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test")


async def test_files_only(tmp_path: Path) -> None:
    path = tmp_path / "sample.bin"
    path.write_bytes(b"0123456789")
    files = Files(FileResponse(path, filename="data.bin", headers={"Cache-Control": "private"}))
    async with client(ApiServices(files_api=files)) as http:
        assert (await http.get("/metadata")).status_code == 404
        assert set((await http.get("/openapi.json")).json()["paths"]) == {"/download", "/stream"}
        part = await http.get("/download", headers={"Range": "bytes=2-5"})
        assert part.status_code == 206
        assert part.content == b"2345"
        assert part.headers["content-range"] == "bytes 2-5/10"
        assert part.headers["cache-control"] == "private"
        assert "data.bin" in part.headers["content-disposition"]
        assert "x-default" not in part.headers
        stream = await http.get("/stream")
        assert stream.status_code == 202
        assert stream.headers["x-stream"] == "yes"
        assert stream.content == b"firstsecond"


async def test_native_response_on_model_route() -> None:
    catalog = Catalog(Response(b"custom", status_code=203, media_type="text/plain", headers={"X-Revision": "3"}))
    async with client(ApiServices(catalog_api=catalog)) as http:
        assert (await http.get("/download")).status_code == 404
        result = await http.get("/metadata")
        assert result.status_code == 203
        assert result.headers["x-revision"] == "3"
        assert result.content == b"custom"
        schema = (await http.get("/openapi.json")).json()["paths"]["/metadata"]["get"]["responses"]["200"]
        assert schema["content"]["application/json"]["schema"]["$ref"].endswith("/Metadata")


async def test_modeled_results_and_empty_registration() -> None:
    async with client(ApiServices()) as http:
        assert (await http.get("/openapi.json")).json()["paths"] == {}
    async with client(ApiServices(files_api=Files(b"raw"), catalog_api=Catalog(Metadata(name="sample")))) as http:
        download = await http.get("/download")
        assert download.content == b"raw"
        assert download.headers["x-default"] == "bound"
        assert (await http.get("/metadata")).json() == {"name": "sample"}
