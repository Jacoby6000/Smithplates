"""A derived select result can also be a stored JSON union payload."""

import json
import os
import subprocess
import sys
from datetime import UTC, datetime, timedelta, timezone
from importlib import import_module
from pathlib import Path
from typing import Protocol
from uuid import UUID

import aiosqlite
import psycopg
import pytest
from pydantic import TypeAdapter

pytestmark = pytest.mark.integration


class PostgresContainer(Protocol):
    def get_connection_url(self) -> str: ...


@pytest.fixture
def output(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    sql = "smithplates.codegen.sql#"
    required: dict[str, object] = {"smithy.api#required": {}}
    key = {"target": "smithy.api#String", "traits": {sql + "sqlPrimaryKey": {}}}
    model = {
        "smithy": "2.0",
        "shapes": {
            sql + "DerivedStruct": {"type": "structure"},
            "app#Event": {
                "type": "structure",
                "traits": {sql + "sqlTable": {"name": "events"}},
                "members": {
                    "id": {"target": "smithy.api#String", "traits": {sql + "sqlPrimaryKey": {}, sql + "sqlUuid": {}}},
                    "started": {
                        "target": "smithy.api#Timestamp",
                        "traits": {**required, "smithy.api#timestampFormat": "epoch-seconds"},
                    },
                },
            },
            "app#Action": {"type": "union", "members": {"place": {"target": "app#Event"}}},
            "app#Item": {
                "type": "structure",
                "traits": {sql + "sqlTable": {"name": "items"}},
                "members": {
                    "id": key,
                    "action": {"target": "app#Action", "traits": {**required, sql + "sqlJson": {}}},
                },
            },
            "app#GetEvent": {
                "type": "operation",
                "traits": {sql + "sqlDeriveSelectOne": {"targetTable": "app#Event"}},
                "input": {"target": sql + "DerivedStruct"},
                "output": {"target": "app#Event"},
            },
            "app#Save": {
                "type": "operation",
                "traits": {sql + "sqlDeriveInsert": {"targetTable": "app#Item"}},
                "input": {"target": sql + "DerivedStruct"},
                "output": {"target": "app#Item"},
            },
            "app#Db": {
                "type": "service",
                "version": "1",
                "traits": {sql + "sqlService": {}},
                "operations": [{"target": "app#GetEvent"}, {"target": "app#Save"}],
            },
        },
    }
    settings = {
        "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "test"}],
        "sqlite": {"enable": True, "migrationLocation": "sqlite"},
        "postgres": {"enable": True, "migrationLocation": "postgres"},
    }
    config = tmp_path / "settings.json"
    config.write_text(json.dumps({"python": {"sql": settings}}))
    subprocess.run(
        [os.environ["SMITHPLATES_BIN"], "--settings", config, "--output", tmp_path],
        input=json.dumps(model),
        text=True,
        check=True,
    )
    subprocess.run(
        [
            sys.executable,
            "-m",
            "mypy",
            "--strict",
            "--explicit-package-bases",
            "--enable-error-code=redundant-expr",
            "generated",
        ],
        cwd=tmp_path / "src",
        env={**os.environ, "MYPYPATH": str(tmp_path / "src")},
        check=True,
    )
    monkeypatch.syspath_prepend(str(tmp_path / "src"))
    return tmp_path


async def round_trip(output: Path, db: aiosqlite.Connection | psycopg.AsyncConnection) -> None:
    models = import_module("generated.app.models.db_models")
    if isinstance(db, aiosqlite.Connection):
        migrations = import_module("generated.app.sqlite.sqlite_migrations")
        await migrations.SqliteMigrationService(db, output / "sqlite").migrate_all()
        repo = import_module("generated.app.sqlite.db_aiosqlite")
        store = repo.DbAiosqliteService(db)
    else:
        migrations = import_module("generated.app.postgres.psycopg_migrations")
        await migrations.PsycopgMigrationService(db, output / "postgres").migrate_all()
        repo = import_module("generated.app.postgres.db_psycopg")
        store = repo.DbPsycopgService(db)
    event_id = UUID(int=1)
    await db.execute("INSERT INTO events (id, started) VALUES ('00000000-0000-0000-0000-000000000001', 1700000000)")
    await db.commit()
    event = await store.get_event(event_id)
    assert event.id == event_id
    instant = datetime(2023, 11, 14, 22, 13, 20, tzinfo=UTC)
    assert event.started == instant
    decoded = {"place": {"id": str(event_id), "started": 1700000000.0}}
    expected = models.validate_action(decoded)
    assert expected.place.id == event_id
    for key, action in [("i", models.ActionPlace(event)), ("number", expected)]:
        saved = await store.save(key, action)
        assert saved.action == expected
        assert isinstance(saved.action.place.started, float)
        assert TypeAdapter(models.Item).dump_python(saved, mode="json", warnings="error")["action"] == decoded
    rows = list(await (await db.execute("SELECT action FROM items")).fetchall())
    assert len(rows) == 2
    for (raw,) in rows:
        stored = json.loads(raw) if isinstance(raw, str) else raw
        assert stored["place"]["started"] == "2023-11-14T22:13:20+00:00"
    for value in [instant.replace(tzinfo=None), instant.astimezone(timezone(timedelta(hours=5)))]:
        assert repo._json_dump_epoch_seconds(value) == instant.isoformat()
    assert repo._json_dump_epoch_seconds(1700000000.125) == "2023-11-14T22:13:20.125000+00:00"


@pytest.mark.sqlite
async def test_sqlite_selected_epoch_payload(output: Path) -> None:
    async with aiosqlite.connect(":memory:") as db:
        await round_trip(output, db)


@pytest.mark.postgres
async def test_postgres_selected_epoch_payload(output: Path, postgres_container: PostgresContainer) -> None:
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url()) as db:
        await round_trip(output, db)
