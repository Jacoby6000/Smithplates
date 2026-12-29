"""API-only tracing for generated adapters. Providers belong to the application."""

from collections.abc import Iterator, Mapping, MutableMapping
from contextlib import contextmanager

from opentelemetry import context as otel_context
from opentelemetry import trace as trace
from opentelemetry.trace.propagation.tracecontext import TraceContextTextMapPropagator

_PROPAGATOR = TraceContextTextMapPropagator()
_HEADERS = frozenset({"traceparent", "tracestate"})
_SCOPES = frozenset({"smithplates.http.server", "smithplates.http.client", "smithplates.db", "smithplates.websocket"})
_ATTRIBUTES = frozenset({
    "smithplates.service",
    "smithplates.operation",
    "smithplates.repository",
    "smithplates.http.side",
    "smithplates.websocket.side",
    "http.request.method",
    "http.route",
    "http.response.status_code",
    "db.system.name",
    "db.operation.name",
})


def extract(headers: Mapping[str, str]) -> otel_context.Context:
    """Start at a clean boundary, even for missing or malformed parents."""
    carrier = {key.lower(): value for key, value in headers.items() if key.lower() in _HEADERS}
    return _PROPAGATOR.extract(carrier, context=otel_context.Context())


def inject(headers: MutableMapping[str, str]) -> None:
    """Replace stale propagation fields on a request-local carrier, sampled or not."""
    for key in tuple(headers):
        if key.lower() in _HEADERS:
            headers.pop(key, None)
    _PROPAGATOR.inject(headers)


@contextmanager
def span(
    scope: str,
    name: str,
    kind: trace.SpanKind,
    attributes: Mapping[str, str | int | bool],
    *,
    context: otel_context.Context | None = None,
) -> Iterator[trace.Span]:
    """Use generated names and modeled attributes only. Never export exception text."""
    if scope not in _SCOPES:
        raise ValueError("Unsupported instrumentation scope")
    token = otel_context.attach(context) if context is not None else None
    try:
        with trace.get_tracer(scope).start_as_current_span(
            name,
            kind=kind,
            attributes={key: value for key, value in attributes.items() if key in _ATTRIBUTES},
            record_exception=False,
            set_status_on_exception=False,
        ) as current:
            try:
                yield current
            except BaseException:
                current.set_status(trace.StatusCode.ERROR)
                raise
    finally:
        if token is not None:
            otel_context.detach(token)
