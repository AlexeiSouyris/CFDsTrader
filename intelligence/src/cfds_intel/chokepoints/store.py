"""Guardado en `chokepoint_transit_days` (ADR 0022 §3 y §4). Solo agregar.

Una fila nueva solo si ese día no estaba o si PortWatch cambió alguna cifra respecto de la última
versión guardada (una revisión). Una lectura igual a la última no se repite.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import date

import psycopg

from cfds_intel.chokepoints.portwatch import TransitDay

Key = tuple[str, date]
Figures = tuple[int, int, int]


@dataclass(frozen=True)
class StoreReport:
    new_days: int
    revisions: int
    unchanged: int


def _figures(r: TransitDay) -> Figures:
    return (r.n_tanker, r.n_total, r.capacity_tanker)


def latest_figures(conn: psycopg.Connection, since: date) -> dict[Key, Figures]:
    rows = conn.execute(
        """
        SELECT DISTINCT ON (chokepoint_id, date)
            chokepoint_id, date, n_tanker, n_total, capacity_tanker
        FROM chokepoint_transit_days WHERE date >= %s
        ORDER BY chokepoint_id, date, available_at DESC
        """,
        (since,),
    ).fetchall()
    return {(r[0], r[1]): (r[2], r[3], r[4]) for r in rows}


def plan_rows(
    rows: Sequence[TransitDay], latest: dict[Key, Figures]
) -> tuple[list[TransitDay], StoreReport]:
    """Qué filas guardar. Si la misma descarga trae un día repetido, gana la última."""
    by_key: dict[Key, TransitDay] = {}
    for r in rows:
        by_key[(r.chokepoint_id, r.date)] = r
    new = rev = same = 0
    out: list[TransitDay] = []
    for key, r in sorted(by_key.items()):
        prev = latest.get(key)
        if prev == _figures(r):
            same += 1
            continue
        if prev is None:
            new += 1
        else:
            rev += 1
        out.append(r)
    return out, StoreReport(new, rev, same)


def insert_days(conn: psycopg.Connection, rows: Sequence[TransitDay]) -> int:
    """Todo o nada: una transacción por lote."""
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO chokepoint_transit_days
                    (chokepoint_id, portname, date, n_tanker, n_total, capacity_tanker,
                     available_at, source_url)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT chokepoint_transit_days_key DO NOTHING
                """,
                (
                    r.chokepoint_id,
                    r.portname,
                    r.date,
                    r.n_tanker,
                    r.n_total,
                    r.capacity_tanker,
                    r.available_at,
                    r.source_url,
                ),
            )
            inserted += cur.rowcount
    return inserted
