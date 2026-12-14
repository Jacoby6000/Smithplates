"""Request-local HTTP metrics for generated adapters, including upgrade handshakes."""

from functools import cache
from time import monotonic
from types import MappingProxyType
from typing import Literal

from opentelemetry import metrics

Side = Literal["server", "client"]
Cause = Literal["cancelled", "transport", "server", "auth", "validation", "client", "decode"]


def _failure(side: Side, status: int | None, cause: str | None) -> Cause | None:
    if cause == "cancelled":
        return "cancelled"
    if cause == "transport" and side == "client":
        return "transport"
    if cause in ("server", "transport") or (status is not None and status >= 500):
        return "server"
    if cause == "auth":
        return "auth"
    if cause == "validation":
        return "validation"
    if status in (401, 403):
        return "auth"
    if status == 422:
        return "validation"
    if cause == "client" or (status is not None and status >= 400):
        return "client"
    if cause == "decode":
        return "decode"
    return None


class _Instruments:
    def __init__(self, side: Side) -> None:
        prefix = f"http.{side}"
        meter = metrics.get_meter(f"smithplates.{prefix}")
        self.active = (
            meter.create_up_down_counter("http.server.active_requests", unit="{request}")
            if side == "server"
            else None
        )
        self.duration = meter.create_histogram(f"{prefix}.request.duration", unit="s")
        self.request_size = meter.create_histogram(f"{prefix}.request.body.size", unit="By")
        self.response_size = meter.create_histogram(f"{prefix}.response.body.size", unit="By")
        self.requests = meter.create_counter("smithplates.http.requests", unit="{request}")
        self.failures = {
            category: meter.create_counter(f"smithplates.http.failures.{category}", unit="{request}")
            for category in ("auth", "validation", "server", "client", "transport", "cancelled", "decode")
        }


@cache
def _instruments(side: Side) -> _Instruments:
    return _Instruments(side)


class Observation:
    """Pass generated identity constants only. Finish after exception mapping."""

    def __init__(
        self, side: Side, service: str, operation: str, route: str, method: str, *, metrics: bool
    ) -> None:
        self.status: int | None = None
        self.cause: str | None = None
        self.request_bytes: int | None = None
        self.response_bytes: int | None = None
        self._side = side
        self._finished = False
        self._category: Cause | None = None
        self._metrics = _instruments(side) if metrics else None
        if self._metrics is None:
            return
        self._identity = MappingProxyType({
            "smithplates.http.side": side,
            "smithplates.service": service,
            "smithplates.operation": operation,
            "http.route": route,
            "http.request.method": method,
        })
        self._start = monotonic()
        if self._metrics.active is not None:
            self._metrics.active.add(1, self._identity)

    def finish(self) -> Cause | None:
        """Classify once, even for traces alone. Network timeouts are transport; verifier faults are server."""
        if self._finished:
            return self._category
        status = self.status if self.status is not None and 100 <= self.status <= 599 else None
        self._category = _failure(self._side, status, self.cause)
        self._finished = True
        instruments = self._metrics
        if instruments is None:
            return self._category
        elapsed = monotonic() - self._start
        if instruments.active is not None:
            instruments.active.add(-1, self._identity)
        attributes: dict[str, str | int] = dict(self._identity)
        if status is not None:
            attributes["http.response.status_code"] = status
        instruments.duration.record(elapsed, attributes)
        instruments.requests.add(1, attributes)
        if self._category is not None:
            instruments.failures[self._category].add(1, attributes)
        if self.request_bytes is not None and self.request_bytes >= 0:
            instruments.request_size.record(self.request_bytes, attributes)
        if self.response_bytes is not None and self.response_bytes >= 0:
            instruments.response_size.record(self.response_bytes, attributes)
        return self._category
