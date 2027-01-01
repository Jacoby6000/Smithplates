"""SQL measurements shared by generated repositories and transaction runners."""

from functools import cache

from opentelemetry import metrics


class _Instruments:
    def __init__(self) -> None:
        meter = metrics.get_meter("smithplates.db")
        self.duration = meter.create_histogram("db.client.operation.duration", unit="s")
        self.operations = meter.create_counter("smithplates.db.operations", unit="{operation}")
        self.errors = meter.create_counter("smithplates.db.errors", unit="{error}")
        self.returned = meter.create_histogram("smithplates.db.rows.returned", unit="{row}")
        self.affected = meter.create_histogram("smithplates.db.rows.affected", unit="{row}")
        self.transaction_duration = meter.create_histogram("smithplates.db.transaction.duration", unit="s")
        self.commits = meter.create_counter("smithplates.db.transaction.commits", unit="{transaction}")
        self.rollbacks = meter.create_counter("smithplates.db.transaction.rollbacks", unit="{transaction}")


_instruments = cache(_Instruments)


def operation(
    attributes: dict[str, str],
    elapsed: float,
    outcome: str,
    returned: int | None,
    affected: int | None,
) -> None:
    instruments = _instruments()
    labels = {**attributes, "smithplates.outcome": outcome}
    instruments.duration.record(elapsed, labels)
    instruments.operations.add(1, labels)
    if outcome == "error":
        instruments.errors.add(1, labels)
    if returned is not None and returned >= 0:
        instruments.returned.record(returned, labels)
    if affected is not None and affected >= 0:
        instruments.affected.record(affected, labels)


def transaction(
    attributes: dict[str, str],
    elapsed: float,
    outcome: str,
    committed: bool,
    rolled_back: bool,
) -> None:
    instruments = _instruments()
    labels = {**attributes, "smithplates.outcome": outcome}
    instruments.transaction_duration.record(elapsed, labels)
    if committed:
        instruments.commits.add(1, labels)
    if rolled_back:
        instruments.rollbacks.add(1, labels)
