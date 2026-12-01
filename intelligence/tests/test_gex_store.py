"""Guardado del GEX contra PostgreSQL real (migración 0067, #1085). Números inventados.

Cada test usa una fuente propia (`t<aleatorio>`): las tablas son de solo agregar.
"""

import json
import os
import secrets
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from decimal import Decimal
from pathlib import Path

import psycopg
import pytest
from test_gex import FIXTURE, NOW, cfg_with_fields

from cfds_intel.gex import __main__ as cli
from cfds_intel.gex.basis import compute_basis, spot_at
from cfds_intel.gex.chain import parse_chain
from cfds_intel.gex.config import BasisTarget, GexConfig
from cfds_intel.gex.levels import compute
from cfds_intel.gex.store import candle_close, insert_snapshot, snapshot_doc

pytestmark = pytest.mark.pg


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def own_cfg() -> GexConfig:
    cfg = cfg_with_fields()
    return replace(cfg, source=replace(cfg.source, name=f"t{secrets.token_hex(6)}"))


def test_insert_snapshot_append_only(conn: psycopg.Connection) -> None:
    cfg = own_cfg()
    chain = parse_chain(FIXTURE, cfg.source.fields)
    at = spot_at(NOW, cfg.basis, cfg.schedule)
    doc = snapshot_doc(cfg, NOW, at, compute(chain, NOW, cfg), [])
    assert insert_snapshot(conn, cfg, NOW, chain, doc) == 16
    row = conn.execute(
        "SELECT regime, call_wall, strikes FROM gex_snapshots WHERE source = %s",
        (cfg.source.name,),
    ).fetchone()
    assert row is not None
    assert row[0] == doc["regime"] and row[1] == Decimal(str(doc["call_wall"]))
    assert row[2] == json.loads(json.dumps(doc["strikes"]))
    n = conn.execute(
        "SELECT count(*) FROM option_chain_quotes WHERE source = %s", (cfg.source.name,)
    ).fetchone()
    assert n == (16,)
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM gex_snapshots WHERE source = %s", (cfg.source.name,))
    # Misma foto dos veces: la clave única lo frena y no queda nada a medias.
    with pytest.raises(psycopg.errors.UniqueViolation):
        insert_snapshot(conn, cfg, NOW, chain, doc)


def test_candle_close_for_basis(conn: psycopg.Connection) -> None:
    src = f"t{secrets.token_hex(6)}"
    end = datetime(2026, 11, 30, 21, 0, tzinfo=UTC)
    for start, close in [(end - timedelta(minutes=15), "6031.25"), (end, "6040")]:
        conn.execute(
            """
            INSERT INTO futures_candles (source, dataset, symbol, contract_id, instrument_id,
                timeframe, start_at, open, high, low, close, volume)
            VALUES (%s, 'GLBX.MDP3', 'ES.c.0', 1, 'US500', '15m', %s, %s, %s, %s, %s, 1)
            """,
            (src, start, close, close, close, close),
        )
    t = BasisTarget("ES", "futures_candles", "US500", src)
    got = candle_close(conn, t, end, 30)
    # La vela que termina a las 21:00, nunca la que empieza a esa hora (todavía no cerró).
    assert got == (end, Decimal("6031.25"))
    b = compute_basis("ES", Decimal(6000), got)
    assert b is not None and b.basis == Decimal("31.25")
    assert candle_close(conn, t, end - timedelta(hours=2), 30) is None


def test_file_mode_run_valid_from_ingest_time(conn: psycopg.Connection) -> None:
    """Opción B: el archivo es de antes; vale desde la ingesta, el spot es de antes (§5b)."""
    cfg = own_cfg()
    captured = NOW - timedelta(minutes=20)
    assert "contratos guardados" in cli.run(cfg, FIXTURE, conn, NOW, captured)
    row = conn.execute(
        "SELECT retrieved_at, spot_at FROM gex_snapshots WHERE source = %s", (cfg.source.name,)
    ).fetchone()
    assert row is not None
    assert row[0] == NOW
    assert row[1] == spot_at(captured, cfg.basis, cfg.schedule) and row[1] < captured


def test_fixture_is_marked_synthetic() -> None:
    path = Path(__file__).parent / "fixtures" / "gex_chain_synthetic.json"
    assert "SINTÉTICO" in json.loads(path.read_text())["_note"]
