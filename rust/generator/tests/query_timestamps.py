"""Check the generated method signatures and the requests received by HTTPX."""

import asyncio
from datetime import UTC, datetime, timedelta, timezone
from typing import get_type_hints

import httpx
from generated.events.calendar.client.events_client import EventsApiClient as AsyncEvents
from generated.events.calendar.client.events_sync_client import EventsApiClient as SyncEvents


async def check() -> None:
    dates = [datetime(2025, 1, 1, tzinfo=UTC), datetime(2025, 1, 2, 1, tzinfo=timezone(timedelta(hours=2)))]
    http_dates = ["Wed, 01 Jan 2025 00:00:00 GMT", "Wed, 01 Jan 2025 23:00:00 GMT"]
    requests: list[httpx.QueryParams] = []

    def capture(request: httpx.Request) -> httpx.Response:
        requests.append(request.url.params)
        return httpx.Response(204)

    with httpx.Client(transport=httpx.MockTransport(capture)) as client:
        sync = SyncEvents(client, "https://example.com")
        sync.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0])
    async with httpx.AsyncClient(transport=httpx.MockTransport(capture)) as async_client:
        events = AsyncEvents(async_client, "https://example.com")
        await events.search(dates=dates, deadlines=dates, seconds=[0.5, 10.0], times=dates, since=dates[0])

    assert len(requests) == 2
    for query in requests:
        assert query.get_list("at") == http_dates, query
        assert query.get_list("before") == http_dates, query
        assert query.get_list("epoch") == ["0.5", "10.0"], query
        assert query.get_list("time") == [date.isoformat() for date in dates], query
        assert query.get_list("since") == http_dates[:1], query

    for method in (SyncEvents.search, AsyncEvents.search):
        hints = get_type_hints(method)
        assert hints["dates"] == hints["deadlines"] == hints["times"] == list[datetime] | None
        assert hints["seconds"] == list[float] | None
        assert hints["since"] == datetime | None


asyncio.run(check())
