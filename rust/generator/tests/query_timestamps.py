"""Check the standalone HTTPX and HTTPX2 packages after strict mypy."""

import asyncio
import sys
from datetime import UTC, datetime, timedelta, timezone
from typing import get_type_hints

import pytest
from generated.events.calendar.client.events_client import EventsApiClient as AsyncEvents
from generated.events.calendar.client.events_sync_client import EventsApiClient as SyncEvents
from generated.events.calendar.model_validation import validate_api_model
from generated.events.summary_output import SummaryOutput

if sys.argv[1] == "httpx2":
    import httpx2 as httpx
else:
    import httpx


async def check() -> None:
    dates = [datetime(2025, 1, 1, tzinfo=UTC), datetime(2025, 1, 2, 1, tzinfo=timezone(timedelta(hours=2)))]
    http_dates = ["Wed, 01 Jan 2025 00:00:00 GMT", "Wed, 01 Jan 2025 23:00:00 GMT"]
    requests: list[httpx.QueryParams] = []

    def capture(request: httpx.Request) -> httpx.Response:
        if request.url.path == "/summary":
            return httpx.Response(200, json={"count": 2})
        assert request.url.path == "/events"
        if not request.url.params:
            return httpx.Response(500)
        requests.append(request.url.params)
        return httpx.Response(204)

    expected = SummaryOutput(count=2)
    assert validate_api_model(SummaryOutput | int, {"count": 2}) == expected
    with httpx.Client(transport=httpx.MockTransport(capture)) as client:
        sync = SyncEvents(client, "https://example.com")
        assert sync.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0]) is None
        assert sync.summary() == expected
        with pytest.raises(httpx.HTTPStatusError):
            sync.search()
    async with httpx.AsyncClient(transport=httpx.MockTransport(capture)) as async_client:
        events = AsyncEvents(async_client, "https://example.com")
        assert (
            await events.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0]) is None
        )
        assert await events.summary() == expected
        with pytest.raises(httpx.HTTPStatusError):
            await events.search()

    assert len(requests) == 2
    for query in requests:
        assert query.get_list("at") == http_dates, query
        assert query.get_list("before") == http_dates, query
        assert query.get_list("epoch") == ["0.5", "10.0"], query
        assert query.get_list("time") == [date.isoformat() for date in dates], query
        assert query.get_list("since") == http_dates[:1], query

    for client_type in (SyncEvents, AsyncEvents):
        hints = get_type_hints(client_type.search)
        assert hints["return"] is type(None)
        assert get_type_hints(client_type.summary)["return"] is SummaryOutput
        assert hints["dates"] == hints["deadlines"] == hints["times"] == list[datetime] | None
        assert hints["seconds"] == list[float] | None
        assert hints["since"] == datetime | None


asyncio.run(check())
