"""Internal scopes for generated SQL repositories and transaction runners."""

from asyncio import CancelledError
from collections.abc import Iterator
from contextlib import contextmanager, nullcontext
from contextvars import ContextVar
from dataclasses import dataclass
from time import monotonic

from . import _otel, _otel_db_metrics


@dataclass
class Operation:
    returned: int | None = None
    affected: int | None = None


@dataclass
class Transaction:
    outcome: str = "unknown"
    committed: bool = False
    rolled_back: bool = False


# The runner also accepts standalone callbacks. Never annotate an unrelated parent.
_operation_span: ContextVar[_otel.trace.Span | None] = ContextVar("smithplates.db.operation", default=None)


@contextmanager
def operation(
    system: str, repository: str, name: str, *, traces: bool, metrics: bool,
) -> Iterator[Operation]:
    attributes = {
        "db.system.name": system,
        "smithplates.repository": repository,
        "smithplates.operation": name,
    }
    scope = _otel.span(
        "smithplates.db", f"{repository}.{name}", _otel.trace.SpanKind.CLIENT, attributes,
    ) if traces else nullcontext()
    with scope as span:
        rows = Operation()
        outcome = "success"
        start = monotonic()
        token = _operation_span.set(span)
        try:
            yield rows
        except BaseException as error:
            outcome = "cancelled" if isinstance(error, CancelledError) else "error"
            raise
        finally:
            _operation_span.reset(token)
            if span is not None:
                span.set_attribute("smithplates.outcome", outcome)
            if metrics:
                _otel_db_metrics.operation(attributes, monotonic() - start, outcome, rows.returned, rows.affected)


@contextmanager
def transaction(
    system: str, *, grouped: bool, traces: bool, metrics: bool,
) -> Iterator[Transaction]:
    attributes = {"db.system.name": system}
    scope = _otel.span(
        "smithplates.db", f"{system}.transaction", _otel.trace.SpanKind.CLIENT, attributes,
    ) if traces and grouped else nullcontext(_operation_span.get() if traces else None)
    with scope as span:
        state = Transaction()
        start = monotonic()
        try:
            yield state
        finally:
            if span is not None:
                span.set_attribute("smithplates.db.transaction.outcome", state.outcome)
                if state.rolled_back:
                    span.set_attribute("smithplates.db.transaction.rolled_back", True)
            if metrics:
                _otel_db_metrics.transaction(
                    attributes, monotonic() - start, state.outcome, state.committed, state.rolled_back,
                )
