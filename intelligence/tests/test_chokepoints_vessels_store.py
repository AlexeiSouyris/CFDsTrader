"""Guardado de buques en las tablas AIS contra PostgreSQL real (ADR 0022 fase 2, #1016, #1032).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Datos inventados, con MMSI al azar de
prueba ('99' adelante) y horas propias. Las tablas solo dejan borrar a la retención, con su llave.
"""

import os
import uuid
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg
import pytest

from cfds_intel.chokepoints.ais import AisPosition, Static
from cfds_intel.chokepoints.config import load_config
from cfds_intel.chokepoints.service import DbSink
from cfds_intel.chokepoints.status import Feed
from cfds_intel.chokepoints.vessels import (
    downsample,
    insert_positions,
    insert_statics,
    purge_older_than,
    status_inputs,
    table_mb,
)

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "chokepoints.toml").read_text())


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def mmsi() -> str:
    return f"99{uuid.uuid4().int % 10**7:07d}"


def pos(at: datetime, m: str | None = None, sog: float = 10.0) -> AisPosition:
    return AisPosition(
        mmsi=m or mmsi(),
        ship_type=80,
        zone_id="chokepoint6",
        chokepoint_id="chokepoint6",
        lat=26.5,
        lon=56.5,
        sog=sog,
        cog=90.0,
        heading=91,
        nav_status=0,
        available_at=at,
    )


def static(at: datetime, m: str) -> Static:
    return Static(
        mmsi=m,
        imo=None,
        name="TEST",
        ship_type=80,
        length_m=250.0,
        beam_m=44.0,
        draught=None,
        destination="FUJAIRAH",
        eta=at + timedelta(days=2),
        category="tanker_crude",
        confidence="baja",
        basis="prueba",
        available_at=at,
    )


def count(conn: psycopg.Connection, m: str) -> int:
    row = conn.execute("SELECT count(*) FROM ais_positions WHERE mmsi = %s", (m,)).fetchone()
    return int(row[0]) if row else 0


def test_guarda_sin_duplicar_y_no_se_modifica(conn: psycopg.Connection) -> None:
    p = pos(datetime.now(UTC))
    assert insert_positions(conn, [p, p]) == 1
    s = static(datetime.now(UTC), p.mmsi)
    assert insert_statics(conn, [s, s]) == 1
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("UPDATE ais_positions SET sog = 1 WHERE mmsi = %s", (p.mmsi,))
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM ais_vessel_statics WHERE mmsi = %s", (p.mmsi,))


def test_retencion_borra_solo_lo_viejo_y_con_llave(conn: psycopg.Connection) -> None:
    now = datetime.now(UTC)
    old, new = pos(now - timedelta(days=400)), pos(now - timedelta(hours=1))
    insert_positions(conn, [old, new])
    assert purge_older_than(conn, 365, now) >= 1
    assert count(conn, old.mmsi) == 0 and count(conn, new.mmsi) == 1
    with pytest.raises(psycopg.errors.RaiseException), conn.transaction():
        conn.execute("SET LOCAL cfds.ais_retention = 'on'")
        conn.execute("DELETE FROM ais_positions WHERE mmsi = %s", (new.mmsi,))
    with pytest.raises(ValueError):
        purge_older_than(conn, 0, now)


def test_submuestreo_deja_una_por_tramo(conn: psycopg.Connection) -> None:
    now = datetime.now(UTC)
    m = mmsi()
    t0 = (now - timedelta(days=8)).replace(minute=0, second=0, microsecond=0)
    rows = [pos(t0 + timedelta(minutes=15 * i), m) for i in range(8)]  # 2 horas
    insert_positions(conn, rows)
    assert downsample(conn, 7, 60, now) >= 6
    assert count(conn, m) == 2


def test_entradas_del_estado(conn: psycopg.Connection) -> None:
    now = datetime.now(UTC)
    m, still = mmsi(), mmsi()
    insert_positions(conn, [pos(now - timedelta(minutes=30), m), pos(now, still, sog=0.1)])
    hits, covered = status_inputs(conn, now, 2, 2.0)
    assert (0, m) in hits["chokepoint6"][0]
    assert all(x != still for _, x in hits["chokepoint6"][0])
    assert 0 in covered


def test_sink_guarda_y_calcula_el_estado(conn: psycopg.Connection) -> None:
    logs: list[str] = []
    cfg = replace(CFG, ais=replace(CFG.ais, max_table_mb=1_000_000))
    sink = DbSink(
        cfg, lambda: psycopg.connect(os.environ["DATABASE_URL"], autocommit=True), logs.append
    )
    now = datetime.now(UTC)
    p = pos(now)
    assert sink.save([p], [static(now, p.mmsi)], now) == 1
    assert sink.stats["statics"] == 1
    sink.status(now, Feed(now, None))
    row = conn.execute(
        "SELECT count(*) FROM chokepoint_ais_status WHERE computed_at = %s", (now,)
    ).fetchone()
    assert row is not None and row[0] == len(CFG.chokepoints)
    assert table_mb(conn) > 0


def test_valores_fuera_de_rango_no_entran(conn: psycopg.Connection) -> None:
    bad = replace(pos(datetime.now(UTC)), zone_id="persian_gulf")  # paso ≠ zona
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_positions(conn, [bad])


def test_linea_base_por_fuente(conn: psycopg.Connection) -> None:
    """ADR 0025: las posiciones de otra fuente no entran en el estado ni en la cobertura."""
    now = datetime.now(UTC)
    m = mmsi()
    insert_positions(conn, [replace(pos(now - timedelta(minutes=5), m), source="datalastic")])
    hits, _ = status_inputs(conn, now, 1, 2.0)
    assert all(x != m for _, x in hits.get("chokepoint6", {}).get(0, []))
    hits, covered = status_inputs(conn, now, 1, 2.0, "datalastic")
    assert (0, m) in hits["chokepoint6"][0] and 0 in covered
    row = conn.execute("SELECT source FROM ais_positions WHERE mmsi = %s", (m,)).fetchone()
    assert row is not None and row[0] == "datalastic"
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_positions(conn, [replace(pos(now), source="aishub")])
