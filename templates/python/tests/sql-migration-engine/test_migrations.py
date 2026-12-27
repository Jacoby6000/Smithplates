"""Exercise the generated runners against real catalogs and committed history."""

import asyncio
import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Protocol

import aiosqlite
import psycopg
import pytest
from generated.records._migration_engine import MigrationService
from generated.records.postgres.psycopg_migrations import PsycopgMigrationService
from generated.records.sqlite.sqlite_migrations import SqliteMigrationService

BASELINE = "v1_initial_schema.sql"


class PostgresContainer(Protocol):
    def get_connection_url(self) -> str: ...


def generate_revision(root: Path, version: int, *, performed: bool = False) -> Path:
    """Generate a bootstrap, an automatic addition, then a manual rename and backfill."""
    binary = os.environ.get(
        "SMITHPLATES_BIN", str(Path(__file__).resolve().parents[4] / "rust/target/debug/smithplates")
    )
    sql: dict[str, object] = {
        "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}],
        "sqlite": {"enable": True, "migrationLocation": "bootstrap/sqlite"},
        "postgres": {"enable": True, "migrationLocation": "bootstrap/postgres"},
        "migrationEngine": {"enabled": True},
    }
    prefix = "smithplates.codegen.sql#"
    members: dict[str, object] = {"id": {"target": "smithy.api#String", "traits": {prefix + "sqlPrimaryKey": {}}}}
    traits: dict[str, object] = {prefix + "sqlTable": {"name": "items"}}
    if version >= 2:
        sql["migrationDiff"] = {"baseline": f"{version - 1}.json", "outputDirectory": "upgrades", "version": version}
        members["label" if version == 2 else "title"] = {"target": "smithy.api#String"}
    if version == 3:
        script = "ALTER TABLE items RENAME COLUMN label TO title;\nUPDATE items SET title = 'ready; now';"
        action = {"performed": "Renamed and backfilled items."} if performed else {"up": script}
        traits[prefix + "sqlManualMigration"] = {
            "version": version,
            "tables": ["records#Item"],
            "sqlite": action,
            "postgres": action,
        }
    model = json.dumps(
        {
            "smithy": "2.0",
            "shapes": {
                "records#Item": {"type": "structure", "traits": traits, "members": members},
                prefix + "DerivedStruct": {"type": "structure"},
                "records#Get": {
                    "type": "operation",
                    "traits": {prefix + "sqlDeriveSelectOne": {"targetTable": "records#Item"}},
                    "input": {"target": prefix + "DerivedStruct"},
                    "output": {"target": "records#Item"},
                },
                "records#Store": {
                    "type": "service",
                    "version": "1",
                    "traits": {prefix + "sqlService": {}},
                    "operations": [{"target": "records#Get"}],
                },
            },
        }
    )
    out = root / ("performed" if performed else f"release-{version}")
    (root / f"{version}.json").write_text(model)
    (root / "settings.json").write_text(json.dumps({"python": {"sql": sql}}))
    subprocess.run(
        [binary, "--settings", "settings.json", "--output", str(out)],
        env={**os.environ, "SMITHY_ROOT_DIR": str(root)},
        input=model,
        text=True,
        check=True,
    )
    return out


async def exercise_revisions(root: Path, db: aiosqlite.Connection | psycopg.AsyncConnection) -> None:
    directory = root / "deployed"
    directory.mkdir()
    if isinstance(db, aiosqlite.Connection):
        dialect = "sqlite"
        service: MigrationService = SqliteMigrationService(db, directory)
    else:
        dialect = "postgres"
        service = PsycopgMigrationService(db, directory)
    initial = generate_revision(root, 1)
    shutil.copy(initial / "bootstrap" / dialect / BASELINE, directory)
    await service.migrate_all()
    await db.execute("INSERT INTO items (id) VALUES ('original')")
    await db.commit()
    for version in (2, 3):
        release = generate_revision(root, version)
        runner = next((release / "src/records" / dialect).glob("*_migrations.py"))
        assert (
            runner.read_bytes()
            == (Path(__file__).parent / "expected/src/generated/records" / dialect / runner.name).read_bytes()
        )
        shutil.copy(release / "upgrades" / dialect / f"v{version:010}_model_diff.sql", directory)
        assert await service.migrate_next()
        assert not await service.migrate_next()
    await service.migrate_all()
    rows = await (await db.execute("SELECT id, title FROM items")).fetchall()
    assert [tuple(row) for row in rows] == [("original", "ready; now")]
    documented = generate_revision(root, 3, performed=True)
    assert not (documented / "upgrades" / dialect).exists()


@pytest.mark.integration
@pytest.mark.sqlite
async def test_sqlite_model_diff(tmp_path: Path) -> None:
    async with aiosqlite.connect(":memory:") as db:
        await exercise_revisions(tmp_path, db)


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_model_diff(tmp_path: Path, postgres_container: PostgresContainer) -> None:
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url(), autocommit=True) as db:
        await db.execute("CREATE SCHEMA upgrades")
        await db.execute("SET search_path TO upgrades")
        await exercise_revisions(tmp_path, db)


async def exercise(
    service: MigrationService,
    db: aiosqlite.Connection | psycopg.AsyncConnection,
    directory: Path,
    dialect: str,
) -> None:
    with pytest.raises(FileNotFoundError, match="No SQL migrations"):
        await service.migrate_all()
    shutil.copy(Path(__file__).parent / "expected/db/migrations" / dialect / BASELINE, directory)
    (directory / "notes.txt").write_text("invalid")
    (directory / "nested.sql").mkdir()
    last = directory / "v10_seed.sql"
    last.write_text("INSERT INTO log VALUES ('a;b'); -- semicolon ;\nINSERT INTO log VALUES ('c');")
    (directory / "v2_log.sql").write_text("CREATE TABLE log (msg TEXT);")
    expected = [BASELINE, "v2_log.sql", last.name]
    assert [p.name for p in service.list_migration_files()] == expected
    assert await service.migrate_next()
    await service.migrate_all()
    await service.migrate_all()
    assert not await service.migrate_next()
    history = await (
        await db.execute("SELECT version, schema_hash FROM _smithplates_migrations ORDER BY position")
    ).fetchall()
    rows = list(history)
    assert [row[0] for row in rows] == expected
    assert rows[0][1] != rows[1][1] == rows[2][1]
    assert await (await db.execute("SELECT msg FROM log ORDER BY msg")).fetchall() == [("a;b",), ("c",)]
    await db.commit()

    original = last.read_bytes()
    last.write_text("SELECT 1")
    with pytest.raises(ValueError, match="Applied migration has changed"):
        await service.migrate_all()
    last.unlink()
    with pytest.raises(ValueError, match="history mismatch"):
        await service.migrate_all()
    last.write_bytes(original)
    inserted = directory / "v3_inserted.sql"
    inserted.write_text("SELECT 1")
    with pytest.raises(ValueError, match="history mismatch"):
        await service.migrate_all()
    inserted.unlink()

    # A retry must be able to create the table again, with no failed history entry.
    step = directory / "v11_retry.sql"
    for failure in ("INSERT INTO missing VALUES (1)", "COMMIT"):
        step.write_text(f"CREATE TABLE retry (id INT); {failure};")
        with pytest.raises((aiosqlite.DatabaseError, psycopg.Error)):
            await service.migrate_next()
    step.write_text("CREATE TABLE retry (id INT);")
    assert await service.migrate_next()
    await db.execute("CREATE INDEX manual_change ON retry (id)")
    await db.commit()
    with pytest.raises(ValueError, match="schema has drifted"):
        await service.migrate_all()
    (directory / "v12_pending.sql").write_text("DROP INDEX manual_change;")
    with pytest.raises(ValueError, match="schema has drifted"):
        await service.migrate_next()


@pytest.mark.integration
@pytest.mark.sqlite
async def test_sqlite_cancel_waiting_writer(tmp_path: Path) -> None:
    (tmp_path / "initial.sql").write_text("CREATE TABLE items (id INT);")
    async with aiosqlite.connect(tmp_path / "db") as writer, aiosqlite.connect(tmp_path / "db") as db:
        await writer.execute("BEGIN IMMEDIATE")
        loop = asyncio.get_running_loop()
        waiting = asyncio.Event()

        def signal_begin(statement: str) -> None:
            if statement == "BEGIN IMMEDIATE":
                loop.call_soon_threadsafe(waiting.set)

        await db.set_trace_callback(signal_begin)
        service = SqliteMigrationService(db, tmp_path)
        task = asyncio.create_task(service.migrate_next())
        await asyncio.wait_for(waiting.wait(), timeout=5)
        task.cancel()
        await writer.rollback()
        with pytest.raises(asyncio.CancelledError):
            await task
        await db.execute("SELECT 1")
        assert not db.in_transaction
        assert await service.migrate_next()


@pytest.mark.integration
@pytest.mark.sqlite
async def test_sqlite_foreign_keys_and_trigger_drift(tmp_path: Path) -> None:
    (tmp_path / "initial.sql").write_text(
        "CREATE TABLE parent (id INTEGER PRIMARY KEY);"
        "CREATE TABLE child (id INT REFERENCES parent(id) ON DELETE CASCADE);"
    )
    async with aiosqlite.connect(":memory:") as db:
        await db.execute("PRAGMA foreign_keys = OFF")
        service = SqliteMigrationService(db, tmp_path)
        await service.migrate_all()
        step = tmp_path / "seed.sql"
        step.write_text("INSERT INTO child VALUES (1);")
        with pytest.raises(aiosqlite.IntegrityError):
            await service.migrate_all()
        assert [row[0] for row in await db.execute_fetchall("PRAGMA foreign_keys")] == [0]
        step.write_text(
            "INSERT INTO parent VALUES (1); INSERT INTO child VALUES (1);"
            "DELETE FROM parent; INSERT INTO parent VALUES (1);"
        )
        await service.migrate_all()
        assert [row[0] for row in await db.execute_fetchall("PRAGMA foreign_keys")] == [0]
        assert await db.execute_fetchall("SELECT * FROM child") == []
        await db.execute(
            "CREATE TRIGGER _smithplates_migrations BEFORE INSERT ON parent BEGIN SELECT RAISE(ABORT, 'denied'); END;"
        )
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_next()


@pytest.mark.integration
@pytest.mark.sqlite
async def test_sqlite_migrations(tmp_path: Path) -> None:
    async with aiosqlite.connect(tmp_path / "db") as db:
        await exercise(SqliteMigrationService(db, tmp_path), db, tmp_path, "sqlite")
    async with aiosqlite.connect(tmp_path / "db") as db:
        with pytest.raises(ValueError, match="schema has drifted"):
            await SqliteMigrationService(db, tmp_path).migrate_all()


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_identity_and_literal_defaults(tmp_path: Path, postgres_container: PostgresContainer) -> None:
    (tmp_path / "initial.sql").write_text(
        "CREATE TABLE files (id INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,"
        r"payload BYTEA DEFAULT '\x01'::bytea, weight DOUBLE PRECISION DEFAULT 1.2345678901234567);"
        "CREATE TABLE labels (id INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY);"
    )
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url(), autocommit=True) as db:
        await db.execute("CREATE SCHEMA assets")
        await db.execute("SET search_path TO assets")
        service = PsycopgMigrationService(db, tmp_path)
        await service.migrate_all()
        await db.execute("SET bytea_output = escape")
        await db.execute("SET extra_float_digits = -2")
        await db.execute("SET standard_conforming_strings = off")
        assert not await service.migrate_next()
        await db.execute("ALTER SEQUENCE files_id_seq RENAME TO temp_seq")
        await db.execute("ALTER SEQUENCE labels_id_seq RENAME TO files_id_seq")
        await db.execute("ALTER SEQUENCE temp_seq RENAME TO labels_id_seq")
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_invalid_index(tmp_path: Path, postgres_container: PostgresContainer) -> None:
    (tmp_path / "initial.sql").write_text("CREATE TABLE users (id INT); CREATE UNIQUE INDEX user_id ON users (id);")
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url(), autocommit=True) as db:
        await db.execute("CREATE SCHEMA accounts")
        await db.execute("SET search_path TO accounts")
        service = PsycopgMigrationService(db, tmp_path)
        await service.migrate_all()
        await db.execute("SET quote_all_identifiers = on")
        assert not await service.migrate_next()
        assert await (await db.execute("SHOW quote_all_identifiers")).fetchone() == ("on",)
        await db.execute("DROP INDEX user_id")
        await db.execute("INSERT INTO users VALUES (1), (1)")
        with pytest.raises(psycopg.errors.UniqueViolation):
            await db.execute("CREATE UNIQUE INDEX CONCURRENTLY user_id ON users (id)")
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_partition_and_time_zone(tmp_path: Path, postgres_container: PostgresContainer) -> None:
    (tmp_path / "initial.sql").write_text(
        "CREATE TABLE events (id INT, ts TIMESTAMPTZ DEFAULT '2025-01-01 00:00:00+00') PARTITION BY LIST (id);"
        "CREATE TABLE first_event PARTITION OF events FOR VALUES IN (1);"
    )
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url(), autocommit=True) as db:
        service = PsycopgMigrationService(db, tmp_path)
        await service.migrate_all()
        await db.execute("SET TIME ZONE 'America/New_York'")
        assert not await service.migrate_next()
        assert await (await db.execute("SHOW TIME ZONE")).fetchone() == ("America/New_York",)
        await db.execute("ALTER TABLE events DETACH PARTITION first_event")
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()


@pytest.mark.integration
@pytest.mark.postgres
async def test_postgres_migrations(tmp_path: Path, postgres_container: PostgresContainer) -> None:
    async with await psycopg.AsyncConnection.connect(postgres_container.get_connection_url()) as db:
        await db.execute("CREATE SCHEMA inventory")
        await db.execute("SET search_path TO inventory, public")
        await db.commit()
        await exercise(PsycopgMigrationService(db, tmp_path), db, tmp_path, "postgres")
        await db.execute("DROP INDEX manual_change")
        await db.commit()
        (tmp_path / "v12_pending.sql").write_text(
            "CREATE TYPE status AS ENUM ('open', 'closed'); CREATE TABLE child (id UUID REFERENCES items(id));"
        )
        service = PsycopgMigrationService(db, tmp_path)
        await service.migrate_all()
        await db.execute("ALTER TABLE child DISABLE TRIGGER ALL")
        await db.commit()
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()
        await db.execute("ALTER TABLE child ENABLE TRIGGER ALL")
        await db.execute("ALTER TYPE status ADD VALUE 'other'")
        await db.commit()
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()
