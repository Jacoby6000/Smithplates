"""Exercise the generated runners against real catalogs and committed history."""

import shutil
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
async def test_sqlite_migrations(tmp_path: Path) -> None:
    async with aiosqlite.connect(tmp_path / "db") as db:
        await exercise(SqliteMigrationService(db, tmp_path), db, tmp_path, "sqlite")
    async with aiosqlite.connect(tmp_path / "db") as db:
        with pytest.raises(ValueError, match="schema has drifted"):
            await SqliteMigrationService(db, tmp_path).migrate_all()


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
        (tmp_path / "v12_pending.sql").write_text("CREATE TYPE status AS ENUM ('open', 'closed');")
        service = PsycopgMigrationService(db, tmp_path)
        await service.migrate_all()
        await db.execute("ALTER TYPE status ADD VALUE 'other'")
        await db.commit()
        with pytest.raises(ValueError, match="schema has drifted"):
            await service.migrate_all()
