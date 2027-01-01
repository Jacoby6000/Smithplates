from contextlib import nullcontext
from functools import cache
from pathlib import Path

import pytest
from opentelemetry.sdk.metrics import MeterProvider
from opentelemetry.sdk.metrics.export import InMemoryMetricReader
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.sampling import ALWAYS_OFF


@pytest.fixture
def runtime(monkeypatch):
    monkeypatch.syspath_prepend(str(Path(__file__).resolve().parents[3]))
    from templates.python.src.http.telemetry import _otel_http

    reader = InMemoryMetricReader()
    provider = MeterProvider(metric_readers=[reader])
    monkeypatch.setattr(_otel_http, "metrics", provider)
    monkeypatch.setattr(_otel_http, "_instruments", cache(_otel_http._Instruments))
    monkeypatch.setattr(_otel_http, "monotonic", iter([12.0, 12.125]).__next__)
    try:
        yield _otel_http, reader
    finally:
        provider.shutdown()


def measurements(reader, side):
    data = reader.get_metrics_data()
    result = {}
    if data is not None:
        for resource in data.resource_metrics:
            for scope in resource.scope_metrics:
                assert scope.scope.name == f"smithplates.http.{side}"
                for metric in scope.metrics:
                    assert metric.name not in result
                    (point,) = metric.data.data_points
                    if hasattr(point, "sum"):
                        assert point.count == 1
                        value = point.sum
                    else:
                        value = point.value
                    result[metric.name] = (metric.unit, value, dict(point.attributes))
    return result


@pytest.mark.parametrize("unsampled", [False, True], ids=["metrics-only", "unsampled"])
@pytest.mark.parametrize(
    ("side", "status", "cause", "expected"),
    [
        ("server", 200, None, None),
        ("client", 204, None, None),
        ("server", 101, None, None),
        ("server", 401, None, "auth"),
        ("client", 403, None, "auth"),
        ("server", 422, None, "validation"),
        ("client", 422, "decode", "validation"),
        ("server", 400, "auth", "auth"),
        ("server", 403, "validation", "validation"),
        ("server", 409, None, "client"),
        ("client", 404, "decode", "client"),
        ("server", 503, "auth", "server"),
        ("client", 500, "decode", "server"),
        ("server", None, "server", "server"),
        ("server", 401, "server", "server"),
        ("server", None, "transport", "server"),
        ("client", None, "transport", "transport"),
        ("client", 503, "transport", "transport"),
        ("server", 500, "cancelled", "cancelled"),
        ("client", None, "cancelled", "cancelled"),
        ("client", None, "client", "client"),
        ("client", 200, "decode", "decode"),
    ],
)
def test_terminal_metrics(runtime, side, status, cause, expected, unsampled):
    http, reader = runtime
    identity = {
        "smithplates.http.side": side,
        "smithplates.service": "Catalog",
        "smithplates.operation": "Read",
        "http.route": "/items/{id}",
        "http.request.method": "GET",
    }
    active = "http.server.active_requests"
    provider = TracerProvider(sampler=ALWAYS_OFF) if unsampled else None
    try:
        with (provider.get_tracer("test").start_as_current_span("test") if provider else nullcontext()) as span:
            if unsampled:
                assert span.get_span_context().is_valid and not span.is_recording()
            observation = http.Observation(side, "Catalog", "Read", "/items/{id}", "GET", metrics=True)
            assert measurements(reader, side) == ({active: ("{request}", 1, identity)} if side == "server" else {})
            observation.status = status
            observation.cause = cause
            assert observation.finish() == expected
            observation.status = 500
            observation.cause = "server"
            assert observation.finish() == expected
    finally:
        if provider:
            provider.shutdown()

    labels = identity if status is None else {**identity, "http.response.status_code": status}
    metrics = {
        f"http.{side}.request.duration": ("s", 0.125, labels),
        "smithplates.http.requests": ("{request}", 1, labels),
    }
    if side == "server":
        metrics[active] = ("{request}", 0, identity)
    if expected:
        metrics[f"smithplates.http.failures.{expected}"] = ("{request}", 1, labels)
    assert measurements(reader, side) == metrics


@pytest.mark.parametrize("side", ["client", "server"])
def test_known_body_sizes(runtime, side):
    http, reader = runtime
    observation = http.Observation(side, "Catalog", "Write", "/items", "POST", metrics=True)
    observation.status = 204
    observation.request_bytes = 123
    observation.response_bytes = 0
    assert observation.finish() is None
    metrics = measurements(reader, side)
    labels = metrics["smithplates.http.requests"][2]
    assert metrics[f"http.{side}.request.body.size"] == ("By", 123, labels)
    assert metrics[f"http.{side}.response.body.size"] == ("By", 0, labels)


@pytest.mark.parametrize(
    ("status", "cause", "expected"), [(101, None, None), (401, None, "auth"), (403, "server", "server")]
)
def test_metrics_disabled(runtime, status, cause, expected):
    http, reader = runtime
    observation = http.Observation("server", "Catalog", "Read", "/items/{id}", "GET", metrics=False)
    assert observation.status is observation.cause is observation.request_bytes is observation.response_bytes is None
    observation.status = status
    observation.cause = cause
    assert observation.finish() == expected
    observation.cause = "cancelled"
    assert observation.finish() == expected
    assert measurements(reader, "server") == {}
