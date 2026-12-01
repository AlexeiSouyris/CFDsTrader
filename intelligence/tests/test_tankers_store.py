"""`tanker_estimates` y `sanctioned_vessels` contra PostgreSQL real (#1048).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Datos inventados, con MMSI al azar de
prueba ('97' adelante) y horas propias en el futuro lejano para no chocar con otros tests.
"""

import os
import uuid
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg
import pytest

from cfds_intel.chokepoints.ais import AisPosition, Static
from cfds_intel.chokepoints.vessels import insert_positions, insert_statics
from cfds_intel.tankers.__main__ import cmd_snapshot
from cfds_intel.tankers.config import load_config
from cfds_intel.tankers.sanctions import SanctionedVessel
from cfds_intel.tankers.store import insert_sanctions, latest_sanctions, purge_older_than

pytestmark = pytest.mark.pg

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "tankers.toml").read_text())


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def mmsi() -> str:
    return f"97{uuid.uuid4().int % 10**7:07d}"


def test_foto_guarda_cargado_quieto_y_sancionado(conn: psycopg.Connection) -> None:
    now = datetime(2090, 1, 1, tzinfo=UTC) + timedelta(minutes=uuid.uuid4().int % 100_000)
    m = mmsi()
    imo = 1_000_000 + uuid.uuid4().int % 8_000_000
    insert_statics(
        conn,
        [
            Static(
                mmsi=m,
                imo=imo,
                name="TEST VLCC",
                ship_type=80,
                length_m=330.0,
                beam_m=60.0,
                draught=20.5,
                destination=None,
                eta=None,
                category="tanker_crude",
                confidence="alta",
                basis="test",
                available_at=now - timedelta(days=9),
            )
        ],
    )
    insert_positions(
        conn,
        [
            AisPosition(
                mmsi=m,
                ship_type=80,
                zone_id="chokepoint6",
                chokepoint_id="chokepoint6",
                lat=25.9,
                lon=56.6,
                sog=0.1,
                cog=None,
                heading=None,
                nav_status=0,
                available_at=now - timedelta(hours=6 * i),
            )
            for i in range(33)
        ],
    )
    vessel = SanctionedVessel(990_000_001, "TEST VLCC", ("IRAN",), None, imo, None)
    assert insert_sanctions(conn, [vessel], now - timedelta(days=1), now) == 1
    assert insert_sanctions(conn, [vessel], now - timedelta(days=1), now) == 0
    listed, at = latest_sanctions(conn, now)
    assert at == now - timedelta(days=1) and any(v.imo == imo for v in listed)

    assert cmd_snapshot(CFG, conn, now) == 0
    row = conn.execute(
        "SELECT load_state, floating_storage, sanction_name, size_class FROM tanker_estimates"
        " WHERE mmsi = %s AND computed_at = %s",
        (m, now),
    ).fetchone()
    assert row == ("laden", True, "TEST VLCC", "VLCC")


def test_solo_agregar_y_retencion_con_llave(conn: psycopg.Connection) -> None:
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM sanctioned_vessels WHERE ent_num = 990000001")
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("UPDATE tanker_estimates SET name = 'X' WHERE mmsi LIKE '97%'")
    with pytest.raises(ValueError):
        purge_older_than(conn, 0, datetime.now(UTC))
    assert purge_older_than(conn, 365, datetime.now(UTC)) >= 0
