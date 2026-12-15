"""Run each factory in its own process."""

from contextlib import asynccontextmanager, contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

import aiosqlite
import httpx
from fastapi import FastAPI
from opentelemetry import metrics, trace
from opentelemetry.exporter.otlp.proto.http.metric_exporter import OTLPMetricExporter
from opentelemetry.exporter.otlp.proto.http.trace_exporter import OTLPSpanExporter
from opentelemetry.sdk.metrics import MeterProvider
from opentelemetry.sdk.metrics.export import PeriodicExportingMetricReader
from opentelemetry.sdk.resources import Resource
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.export import BatchSpanProcessor

from generated.fixture.api.backend import app_factory as records
from generated.fixture.api.backend.client.client_registry import create_api_clients
from generated.fixture.api.gateway import app_factory as items
from generated.fixture.api.gateway.app_services import AuthContext, AuthCredential
from generated.fixture.api.item import Item
from generated.fixture.api.missing_item import MissingItem
from generated.fixture.api.unavailable import Unavailable
from generated.fixture.db.sqlite.record_repository_aiosqlite import (
    RecordRepositoryAiosqliteService,
)


def application(lifespan) -> FastAPI:
    return FastAPI(
        lifespan=lifespan,
        telemetry={"tracing": False, "metrics": False, "logs": False, "auto_configure": False},
    )


@contextmanager
def sdk(service: str):
    endpoint = "http://127.0.0.1:4318/v1"
    resource = Resource.create({"service.name": service})
    tracer_provider = TracerProvider(resource=resource)
    spans = OTLPSpanExporter(endpoint=f"{endpoint}/traces")
    tracer_provider.add_span_processor(BatchSpanProcessor(spans))
    trace.set_tracer_provider(tracer_provider)
    exporter = OTLPMetricExporter(endpoint=f"{endpoint}/metrics")
    reader = PeriodicExportingMetricReader(exporter, export_interval_millis=5000)
    meter_provider = MeterProvider(resource=resource, metric_readers=[reader])
    metrics.set_meter_provider(meter_provider)
    try:
        yield
    finally:
        tracer_provider.shutdown()
        meter_provider.shutdown()


class DemoAuth:
    async def verify(self, credential: AuthCredential) -> str | None:
        return "reader" if credential.value == "demo" else None


class Items:
    def __init__(self, client: httpx.AsyncClient):
        self.client = create_api_clients(client, base_url="http://127.0.0.1:8001").records_client

    async def lookup_item(
        self, auth: AuthContext, id_: int, value: str
    ) -> Item | MissingItem | Unavailable:
        with trace.get_tracer("demo").start_as_current_span(
            "lookup", record_exception=False, set_status_on_exception=False
        ):
            return await self.client.get_record(id_)


def gateway() -> FastAPI:
    client = httpx.AsyncClient()

    @asynccontextmanager
    async def lifespan(app: FastAPI):
        with sdk("gateway"):
            async with client:
                yield

    app = application(lifespan)
    api = Items(client)
    items.configure_services(app, items.ApiServices(items_api=api), DemoAuth())
    return app


class Records:
    def __init__(self, database: Path):
        self.database = database

    async def get_record(self, id_: int) -> Item | MissingItem:
        async with aiosqlite.connect(self.database) as connection:
            row = await RecordRepositoryAiosqliteService(connection).read_record(id_)
        return Item(value=row.value) if row else MissingItem(message="Not found")


def backend() -> FastAPI:
    directory = TemporaryDirectory()
    database = Path(directory.name) / "demo.sqlite"

    @asynccontextmanager
    async def lifespan(app: FastAPI):
        with sdk("backend"), directory:
            schema = Path("build/smithy/source/smithplates/db/migrations/sqlite/v1_initial_schema.sql")
            async with aiosqlite.connect(database) as connection:
                await connection.executescript(schema.read_text())
                await connection.execute("INSERT INTO records (value) VALUES ('sample')")
                await connection.commit()
            yield

    app = application(lifespan)
    records.configure_services(app, records.ApiServices(records_api=Records(database)))
    return app
