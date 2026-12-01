"""Guardado de la cadena y de la foto de GEX, y lectura de la vela propia para la base (#1085).

Tablas de la migración 0067, de solo agregar. Cadena y foto van en **una** transacción.
"""

import json
from datetime import datetime, timedelta
from decimal import Decimal

import psycopg

from cfds_intel.gex.basis import Basis
from cfds_intel.gex.chain import Chain
from cfds_intel.gex.config import BasisTarget, GexConfig
from cfds_intel.gex.levels import GexResult
from cfds_intel.utc import utc_z

CANDLE_SECS = 15 * 60


def snapshot_doc(
    cfg: GexConfig,
    retrieved_at: datetime,
    spot_at: datetime,
    r: GexResult,
    bases: list[Basis],
) -> dict[str, object]:
    """Un documento de `gex_snapshot.v1`."""
    return {
        "source": cfg.source.name,
        "underlying": cfg.source.underlying,
        "retrieved_at": utc_z(retrieved_at),
        "spot": str(r.spot),
        "spot_at": utc_z(spot_at),
        "contracts_used": r.contracts_used,
        "gamma_source": r.gamma_source,
        "total_gex": str(r.total_gex),
        "regime": r.regime,
        "zero_gamma": None if r.zero_gamma is None else str(r.zero_gamma),
        "call_wall": None if r.call_wall is None else str(r.call_wall),
        "put_wall": None if r.put_wall is None else str(r.put_wall),
        "strikes": [
            {
                "strike": str(s.strike),
                "call_gex": str(s.call_gex),
                "put_gex": str(s.put_gex),
                "net_gex": str(s.net_gex),
            }
            for s in r.strikes
        ],
        "top_levels": [str(k) for k in r.top_levels],
        "basis": [b.to_contract() for b in bases],
    }


def candle_close(
    conn: psycopg.Connection, t: BasisTarget, end: datetime, max_lag_minutes: int
) -> tuple[datetime, Decimal] | None:
    """La vela de 15 m propia que termina en `(end - max_lag, end]`, la más nueva."""
    lo = end - timedelta(minutes=max_lag_minutes) - timedelta(seconds=CANDLE_SECS)
    hi = end - timedelta(seconds=CANDLE_SECS)
    if t.table == "candles":
        sql = (
            "SELECT start_at, close FROM candles WHERE instrument_id = %s AND timeframe = '15m'"
            " AND start_at > %s AND start_at <= %s ORDER BY start_at DESC LIMIT 1"
        )
        args: tuple[object, ...] = (t.instrument_id, lo, hi)
    else:
        sql = (
            "SELECT start_at, close FROM futures_candles WHERE source = %s"
            " AND instrument_id = %s AND timeframe = '15m'"
            " AND start_at > %s AND start_at <= %s ORDER BY start_at DESC LIMIT 1"
        )
        args = (t.source, t.instrument_id, lo, hi)
    with conn.cursor() as cur:
        cur.execute(sql, args)
        row = cur.fetchone()
    if row is None:
        return None
    start, close = row
    return start + timedelta(seconds=CANDLE_SECS), Decimal(close)


def insert_snapshot(
    conn: psycopg.Connection,
    cfg: GexConfig,
    retrieved_at: datetime,
    chain: Chain,
    doc: dict[str, object],
) -> int:
    """Cadena + foto, todo o nada. Devuelve cuántos contratos guardó."""
    src, und = cfg.source.name, cfg.source.underlying
    with conn.transaction(), conn.cursor() as cur:
        cur.executemany(
            """
            INSERT INTO option_chain_quotes (source, underlying, retrieved_at, spot, symbol, root,
                expiry, option_type, strike, open_interest, iv, gamma)
            VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
            """,
            [
                (
                    src,
                    und,
                    retrieved_at,
                    chain.spot,
                    q.symbol,
                    q.root,
                    q.expiry,
                    q.option_type,
                    q.strike,
                    q.open_interest,
                    q.iv,
                    q.gamma,
                )
                for q in chain.quotes
            ],
        )
        cur.execute(
            """
            INSERT INTO gex_snapshots (source, underlying, retrieved_at, spot, spot_at,
                contracts_used, gamma_source, total_gex, regime, zero_gamma, call_wall, put_wall,
                strikes, top_levels, basis)
            VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
            """,
            (
                src,
                und,
                retrieved_at,
                doc["spot"],
                doc["spot_at"],
                doc["contracts_used"],
                doc["gamma_source"],
                doc["total_gex"],
                doc["regime"],
                doc["zero_gamma"],
                doc["call_wall"],
                doc["put_wall"],
                json.dumps(doc["strikes"]),
                json.dumps(doc["top_levels"]),
                json.dumps(doc["basis"]),
            ),
        )
    return len(chain.quotes)
