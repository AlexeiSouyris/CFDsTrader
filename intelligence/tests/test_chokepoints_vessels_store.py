"""Guardado de buques en `vessel_positions` contra PostgreSQL real (ADR 0022 fase 2, #1016).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Datos inventados, con MMSI al azar de
prueba ('99' adelante) y horas propias. La tabla solo deja borrar a la retención, con su llave.
"""

import os
import uuid
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg
import pytest

from cfds_intel.chokepoints.ais import VesselPosition
from cfds_intel.chokepoints.config import load_config
from cfds_intel.chokepoints.service import DbSink
from cfds_intel.chokepoints.vessels import insert_positions, purge_older_than, table_mb

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "chokepoints.toml").read_text())


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def pos(at: datetime, mmsi: str | None = None) -> VesselPosition:
    return VesselPosition(
        mmsi=mmsi or f"99{uuid.uuid4().int % 10**7:07d}",
        imo=None,
        name="TEST",
        ship_type=80,
        chokepoint_id="chokepoint6",
        lat=26.5,
        lon=56.5,
        sog=10.0,
        cog=90.0,
        draught=None,
        destination=None,
        available_at=at,
    )


def count(conn: psycopg.Connection, mmsi: str) -> int:
    row = conn.execute("SELECT count(*) FROM vessel_positions WHERE mmsi = %s", (mmsi,)).fetchone()
    return int(row[0]) if row else 0


def test_guarda_sin_duplicar_y_no_se_modifica(conn: psycopg.Connection) -> None:
    p = pos(datetime.now(UTC))
    assert insert_positions(conn, [p, p]) == 1
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("UPDATE vessel_positions SET sog = 1 WHERE mmsi = %s", (p.mmsi,))
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM vessel_positions WHERE mmsi = %s", (p.mmsi,))


def test_retencion_borra_solo_lo_viejo_y_con_llave(conn: psycopg.Connection) -> None:
    now = datetime.now(UTC)
    old, new = pos(now - timedelta(days=400)), pos(now - timedelta(hours=1))
    insert_positions(conn, [old, new])
    assert purge_older_than(conn, 365, now) >= 1
    assert count(conn, old.mmsi) == 0 and count(conn, new.mmsi) == 1
    # Sin llave, ni lo viejo se puede borrar.
    old2 = pos(now - timedelta(days=400))
    insert_positions(conn, [old2])
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM vessel_positions WHERE mmsi = %s", (old2.mmsi,))
    # Con llave, lo de menos de un día no se borra aunque se pida.
    with pytest.raises(psycopg.errors.RaiseException), conn.transaction():
        conn.execute("SET LOCAL cfds.vessel_retention = 'on'")
        conn.execute("DELETE FROM vessel_positions WHERE mmsi = %s", (new.mmsi,))
    with pytest.raises(ValueError):
        purge_older_than(conn, 0, now)


def test_tope_de_disco_deja_de_guardar(conn: psycopg.Connection) -> None:
    assert table_mb(conn) >= 0
    logs: list[str] = []
    cfg = replace(CFG, ais=replace(CFG.ais, max_table_mb=10))
    sink = DbSink(
        cfg, lambda: psycopg.connect(os.environ["DATABASE_URL"], autocommit=True), logs.append
    )
    p = pos(datetime.now(UTC))
    if table_mb(conn) >= 10:
        assert sink.save([p], datetime.now(UTC)) == 0 and any("tope" in m for m in logs)
    else:
        assert sink.save([p], datetime.now(UTC)) == 1
        assert sink.stats["saved"] == 1


def test_valores_fuera_de_rango_no_entran(conn: psycopg.Connection) -> None:
    bad = replace(pos(datetime.now(UTC)), ship_type=70)
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_positions(conn, [bad])
