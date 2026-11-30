"""Conteo de conflicto de GDELT por paso estrecho contra PostgreSQL real (ADR 0022, #997).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Los eventos son inventados, en una hora al
azar antes de 1990 y con un país que no existe en FIPS ('ZZ'), así no cruzan datos reales ni de
otros tests. Las tablas son de solo agregar y no se pueden limpiar.
"""

import os
import uuid
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

import psycopg
import pytest

from cfds_intel.chokepoints.config import load_config
from cfds_intel.chokepoints.conflict import count_conflict, insert_counts

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

ROOT = Path(__file__).resolve().parents[2]
BASE = load_config((ROOT / "config" / "chokepoints.toml").read_text())


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def slot() -> datetime:
    """Una hora de lote de GDELT (múltiplo de 15 min) al azar entre 1950 y 1990."""
    minutes = uuid.uuid4().int % (40 * 365 * 24 * 4)
    return datetime(1950, 1, 1, tzinfo=UTC) + timedelta(minutes=15 * minutes)


def event(conn: psycopg.Connection, at: datetime, country: str, quad: int) -> None:
    conn.execute(
        """
        INSERT INTO gdelt_events
            (global_event_id, batch_at, available_at, retrieved_at, event_date, event_code,
             event_base_code, event_root_code, quad_class, goldstein_scale, num_mentions,
             num_sources, num_articles, avg_tone, action_country_code, source_url)
        VALUES (%s, %s, %s, %s, %s, '190', '190', '19', %s, -10, 1, 1, 1, -5, %s, 'https://x')
        """,
        (
            uuid.uuid4().int % (2**62) + 1,
            at,
            at,
            at,
            date(at.year, at.month, at.day),
            quad,
            country,
        ),
    )


def test_cuenta_solo_lo_disponible_en_la_ventana(conn: psycopg.Connection) -> None:
    t = slot()
    cp = replace(BASE.chokepoints[0], countries=("ZZ",))
    cfg = replace(
        BASE, chokepoints=(cp,), conflict=replace(BASE.conflict, quad_classes=(4,), window_days=7)
    )
    event(conn, t - timedelta(days=1), "ZZ", 4)  # cuenta
    event(conn, t, "ZZ", 4)  # cuenta: el borde de computed_at entra
    event(conn, t - timedelta(days=7), "ZZ", 4)  # no: el borde de inicio queda afuera
    event(conn, t + timedelta(minutes=15), "ZZ", 4)  # no: futuro
    event(conn, t - timedelta(days=1), "ZZ", 3)  # no: conflicto verbal no está en la config
    event(conn, t - timedelta(days=1), "ZY", 4)  # no: otro país
    rows = count_conflict(conn, cfg, t)
    assert [(r.chokepoint_id, r.n_events, r.countries, r.quad_classes) for r in rows] == [
        (cp.id, 2, ("ZZ",), (4,))
    ]
    assert insert_counts(conn, rows) == 1
    assert insert_counts(conn, rows) == 0
    got = conn.execute(
        "SELECT n_events, countries, quad_classes FROM chokepoint_conflict_counts "
        "WHERE chokepoint_id = %s AND computed_at = %s",
        (cp.id, t),
    ).fetchall()
    assert got == [(2, ["ZZ"], [4])]
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM chokepoint_conflict_counts WHERE computed_at = %s", (t,))


def test_hora_sin_zona_falla(conn: psycopg.Connection) -> None:
    with pytest.raises(ValueError):
        count_conflict(conn, BASE, datetime(1980, 1, 1))
