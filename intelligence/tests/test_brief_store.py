"""`daily_briefs` (migración 0070) y las consultas de hechos contra PostgreSQL real (#1122).

Necesitan `DATABASE_URL` con las migraciones aplicadas. La tabla es de solo agregar y no se puede
limpiar: cada test usa un día propio de un rango reservado (antes de 1900).
"""

import os
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg
import pytest
from psycopg.types.json import Json

from cfds_intel.brief import store
from cfds_intel.brief.facts import gather, load_brief_config
from cfds_intel.brief.generate import compose
from cfds_intel.llm.config import load

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

ROOT = Path(__file__).resolve().parents[2]
LLM = load(ROOT / "config" / "llm.toml")
CFG = load_brief_config(LLM.raw, ROOT / "config" / "chokepoints.toml")


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def free_day(conn: psycopg.Connection) -> datetime:
    row = conn.execute(
        "SELECT max(brief_date) FROM daily_briefs WHERE brief_date < '1900-01-01'"
    ).fetchone()
    last = None if row is None else row[0]
    day = datetime(1000, 1, 1, 6, tzinfo=UTC)
    if last is not None:
        day = datetime(last.year, last.month, last.day, 6, tzinfo=UTC) + timedelta(days=1)
    return day


def test_insert_exists_and_append_only(conn: psycopg.Connection) -> None:
    now = free_day(conn)
    assert not store.exists(conn, now.date())
    doc = compose(now.date(), now, [], LLM, CFG, None)
    store.insert(conn, doc)
    assert store.exists(conn, now.date())
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute(
            "UPDATE daily_briefs SET generator = 'llm' WHERE brief_date = %s", (now.date(),)
        )
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM daily_briefs WHERE brief_date = %s", (now.date(),))


def test_document_must_match_row(conn: psycopg.Connection) -> None:
    now = free_day(conn)
    doc = compose(now.date(), now, [], LLM, CFG, None)
    doc["brief_date"] = (now.date() + timedelta(days=1)).isoformat()
    with pytest.raises(psycopg.errors.CheckViolation):
        conn.execute(
            "INSERT INTO daily_briefs (brief_date, generated_at, generator, document) "
            "VALUES (%s, %s, 'plantilla', %s::jsonb)",
            (now.date(), now, Json(doc)),
        )


def test_gather_queries_run(conn: psycopg.Connection) -> None:
    # Hora en el pasado lejano: ninguna fila, pero todas las consultas corren contra el esquema.
    assert gather(conn, datetime(1001, 1, 1, 6, tzinfo=UTC), CFG) == []
