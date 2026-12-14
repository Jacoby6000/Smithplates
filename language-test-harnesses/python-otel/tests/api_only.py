"""Exercise generated boundaries without a provider, SDK or exporter."""

import asyncio
from importlib.util import find_spec
from pathlib import Path

import aiosqlite

from generated.fixture.db.sqlite.record_repository_aiosqlite import RecordRepositoryAiosqliteService
from loopback import ROW, Records, application, lookup


async def main():
    assert find_spec("opentelemetry.sdk") is None
    root = Path(__file__).resolve().parents[1] / "target/build/smithy/source/smithplates"
    async with aiosqlite.connect(":memory:") as connection:
        await connection.executescript((root / "db/migrations/sqlite/v1_initial_schema.sql").read_text())
        repository = RecordRepositoryAiosqliteService(connection)
        record = await repository.create_record(ROW)
        async with application(Records(repository), "async") as caller:
            response = await lookup(caller, record.id)
            assert response.status_code == 200 and response.json() == {"value": ROW}


if __name__ == "__main__":
    asyncio.run(main())
