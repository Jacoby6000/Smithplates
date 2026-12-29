"""Exercise Python module attributes in combined FastAPI and client output."""

import asyncio
import sys

from fastapi import FastAPI
from generated.filters.__file__ import Model__file___ as Status
from generated.filters.find_output import FindOutput
from generated.filters.search import app_factory as search
from generated.filters.search.client.files_client import FilesApiClient as Search
from generated.sample.__file__ import Model__file___ as File
from generated.sample.__name__ import Model__name__ as Name
from generated.sample.files import app_factory as files
from generated.sample.files.client import client_response
from generated.sample.files.client.files_client import FilesApiClient
from generated.sample.files.client.files_sync_client import FilesApiClient as SyncFiles
from generated.sample.files.client.metadata_client import MetadataApiClient
from generated.sample.files.client.metadata_sync_client import MetadataApiClient as SyncMetadata
from generated.sample.model__file__ import Model__file__

if sys.argv[1] == "httpx2":
    import httpx2 as httpx
else:
    import httpx


class Service:
    async def read(self) -> File:
        return File(other=Model__file__(label="abc"))

    async def get_name(self) -> Name:
        return Name(count=2)

    async def find(self, status: Status) -> FindOutput:
        assert isinstance(status, Status)
        return FindOutput(label=status.value)


async def check() -> None:
    assert client_response.__name__ == "generated.sample.files.client.client_response"
    url = "https://example.com"
    service = Service()
    app = FastAPI()
    files.configure_services(app, files.ApiServices(service, service))
    assert set(app.openapi()["paths"]) == {"/files", "/name"}
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app)) as client:
        file = await FilesApiClient(client, url).read()
        assert file == await service.read()
        assert isinstance(file.other, Model__file__) and file.other.label == "abc"
        assert client_response.read_binding.operation.variant_for(file).type_name == "__file__"
        assert await MetadataApiClient(client, url).get_name() == await service.get_name()
        response = await client.get(url + "/name")
        operation = client_response.get_name_binding.operation
        named = client_response.parse_client_response(response, operation)
        assert named == Name(count=2)
        assert operation.variant_for(named).type_name == "__name__"

    def capture(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"other": {"label": "abc"}} if request.url.path == "/files" else {"count": 2})

    with httpx.Client(transport=httpx.MockTransport(capture)) as client:
        assert SyncFiles(client, url).read() == await service.read()
        assert SyncMetadata(client, url).get_name() == await service.get_name()

    app = FastAPI()
    search.configure_services(app, search.ApiServices(service))
    parameter = app.openapi()["paths"]["/find"]["get"]["parameters"][0]
    assert parameter["name"] == "status" and parameter["schema"]["default"] == "closed"
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app)) as client:
        assert await Search(client, url).find(Status.OPEN) == FindOutput(label="open")
        assert (await client.get(url + "/find")).json() == {"label": "closed"}


asyncio.run(check())
