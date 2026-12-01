"""Lectura de las series de ¿Y si…? desde PostgreSQL (#1041). Solo lectura.

- `futures_bars_1d`: un día UTC por fila; su cierre se conoce a las 00:00 del día siguiente. Si un
  día tiene dos filas (cambio de contrato de un continuo), queda la de mayor volumen.
- `treasury_yields` y `vix_daily`: la **primera** publicación de cada fecha (una corrección
  posterior no se conocía en ese momento).
- `daily_candles`: apertura en `start_at`, cierre en `end_at`.
"""

from datetime import timedelta

import psycopg

from cfds_intel.analogs.whatif.config import SeriesRef
from cfds_intel.analogs.whatif.episodes import Obs, TBar

DAY = timedelta(days=1)


def load_obs(conn: psycopg.Connection, ref: SeriesRef) -> list[Obs]:
    if ref.table == "futures_bars_1d":
        rows = conn.execute(
            "SELECT DISTINCT ON (start_at) start_at, open, close FROM futures_bars_1d "
            "WHERE instrument_id = %s ORDER BY start_at, volume DESC",
            (ref.id,),
        ).fetchall()
        return [Obs(s.date(), s, s + DAY, o, c) for s, o, c in rows]
    if ref.table == "treasury_yields":
        rows = conn.execute(
            "SELECT DISTINCT ON (ref_date) ref_date, published_at, yield_pct FROM treasury_yields "
            "WHERE tenor = %s ORDER BY ref_date, published_at",
            (ref.id,),
        ).fetchall()
        return sorted((Obs(d, p, p, None, v) for d, p, v in rows), key=lambda o: o.known)
    if ref.table == "vix_daily":
        rows = conn.execute(
            "SELECT DISTINCT ON (ref_date) ref_date, published_at, close FROM vix_daily "
            "ORDER BY ref_date, published_at"
        ).fetchall()
        return sorted((Obs(d, p, p, None, v) for d, p, v in rows), key=lambda o: o.known)
    rows = conn.execute(
        "SELECT day, start_at, end_at, open, close FROM daily_candles "
        "WHERE instrument_id = %s ORDER BY day",
        (ref.id,),
    ).fetchall()
    return [Obs(d, s, e, o, c) for d, s, e, o, c in rows]


def load_target(conn: psycopg.Connection, ref: SeriesRef) -> list[TBar]:
    return [TBar(o.known, o.close) for o in load_obs(conn, ref)]
