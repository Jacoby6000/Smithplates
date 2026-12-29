"""Import both model modules before any generated client or server code."""

import asyncio
import sys

from fastapi import FastAPI

# isort: off
if sys.argv[2] == "parent-first":
    from generated.paths.model__path___ import __path__ as PathModel
    from generated.paths.details.result import Result
else:
    from generated.paths.details.result import Result
    from generated.paths.model__path___ import __path__ as PathModel
# isort: on

if sys.argv[1] == "httpx2":
    import httpx2 as httpx
else:
    import httpx


async def check() -> None:
    path = PathModel(count=1)
    result = Result(count=2)

    from generated.paths.archive import app_factory
    from generated.paths.archive.client import client_response
    from generated.paths.archive.client.files_client import FilesApiClient
    from generated.paths.model__path__ import Model__path__

    class Service:
        async def get_path(self) -> PathModel:
            return path

        async def get_result(self) -> Result:
            return result

        async def get_entry(self) -> Model__path__:
            return Model__path__(entry=path)

    app = FastAPI()
    app_factory.configure_services(app, app_factory.ApiServices(Service()))
    assert client_response.get_path_binding.operation.type_name_for_status(200) == "__path__"
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app)) as client:
        files = FilesApiClient(client, "https://example.com")
        assert await files.get_path() == path
        assert await files.get_result() == result
        assert await files.get_entry() == Model__path__(entry=path)


asyncio.run(check())
