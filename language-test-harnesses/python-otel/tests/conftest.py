import os
import sys
from dataclasses import dataclass
from pathlib import Path

import pytest
from opentelemetry import metrics, trace
from opentelemetry.sdk.metrics import MeterProvider
from opentelemetry.sdk.metrics.export import InMemoryMetricReader
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.export import SimpleSpanProcessor
from opentelemetry.sdk.trace.export.in_memory_span_exporter import InMemorySpanExporter

VARIANT = os.environ.get("SMITHPLATES_OTEL_VARIANT", "default")
TARGET = "target" if VARIANT == "default" else f"target-{VARIANT}"
GENERATED = Path(__file__).resolve().parents[1] / TARGET / "build/smithy/source/smithplates"
sys.path.insert(0, str(GENERATED / "src"))


@pytest.fixture(scope="session")
def generated_root() -> Path:
    return GENERATED


@pytest.fixture(scope="session")
def postgres_server():
    if dsn := os.environ.get("SMITHPLATES_TEST_POSTGRES_DSN"):
        yield dsn
    else:
        from testcontainers.community.postgres import PostgresContainer

        with PostgresContainer("postgres:16-alpine", driver=None) as server:
            yield server.get_connection_url()


@dataclass(frozen=True)
class Telemetry:
    exporter: InMemorySpanExporter
    reader: InMemoryMetricReader

    def spans(self):
        return self.exporter.get_finished_spans()

    def metrics(self):
        data = self.reader.get_metrics_data()
        if data is None:
            return []
        return [
            metric
            for resource in data.resource_metrics
            for scope in resource.scope_metrics
            for metric in scope.metrics
        ]

    def points(self, name: str):
        return [
            point
            for metric in self.metrics()
            if metric.name == name
            for point in metric.data.data_points
        ]


@pytest.fixture(scope="session")
def providers():
    exporter = InMemorySpanExporter()
    reader = InMemoryMetricReader()
    traces = TracerProvider()
    traces.add_span_processor(SimpleSpanProcessor(exporter))
    meters = MeterProvider(metric_readers=[reader])
    trace.set_tracer_provider(traces)
    metrics.set_meter_provider(meters)
    try:
        yield Telemetry(exporter, reader)
    finally:
        meters.shutdown()
        traces.shutdown()


@pytest.fixture
def telemetry(providers):
    """Spans start empty; compare cumulative metric points before and after work."""
    providers.exporter.clear()
    return providers
