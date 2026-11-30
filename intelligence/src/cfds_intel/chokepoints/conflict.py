"""Eventos de conflicto de GDELT cerca de cada paso estrecho (ADR 0022 §1, #997).

Cuenta, en `gdelt_events` (ADR 0020), los eventos cuyo país del hecho (`action_country_code`,
FIPS 10-4) está entre los ribereños del paso y cuyo `quad_class` está en la config, con
`available_at` en la ventana `(computed_at - window_days, computed_at]`. Solo lo que ya estaba
disponible: nada del futuro. Guarda una fila por paso en `chokepoint_conflict_counts`.
"""

from dataclasses import dataclass
from datetime import datetime, timedelta

import psycopg

from cfds_intel.chokepoints.config import ChokepointsConfig


@dataclass(frozen=True)
class ConflictCount:
    """Una fila de `chokepoint_conflict_counts` (contrato `chokepoint_conflict_count.v1`)."""

    chokepoint_id: str
    computed_at: datetime
    window_days: int
    countries: tuple[str, ...]
    quad_classes: tuple[int, ...]
    n_events: int


def count_conflict(
    conn: psycopg.Connection, cfg: ChokepointsConfig, computed_at: datetime
) -> list[ConflictCount]:
    if computed_at.tzinfo is None:
        raise ValueError("computed_at tiene que tener zona horaria (UTC)")
    w = cfg.conflict.window_days
    start = computed_at - timedelta(days=w)
    out: list[ConflictCount] = []
    for c in cfg.chokepoints:
        row = conn.execute(
            """
            SELECT count(*) FROM gdelt_events
            WHERE action_country_code = ANY(%s) AND quad_class = ANY(%s)
              AND available_at > %s AND available_at <= %s
            """,
            (list(c.countries), list(cfg.conflict.quad_classes), start, computed_at),
        ).fetchone()
        n = int(row[0]) if row is not None else 0
        out.append(ConflictCount(c.id, computed_at, w, c.countries, cfg.conflict.quad_classes, n))
    return out


def insert_counts(conn: psycopg.Connection, rows: list[ConflictCount]) -> int:
    """Todo o nada: una transacción por lote."""
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO chokepoint_conflict_counts
                    (chokepoint_id, computed_at, window_days, countries, quad_classes, n_events)
                VALUES (%s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT chokepoint_conflict_counts_key DO NOTHING
                """,
                (
                    r.chokepoint_id,
                    r.computed_at,
                    r.window_days,
                    list(r.countries),
                    list(r.quad_classes),
                    r.n_events,
                ),
            )
            inserted += cur.rowcount
    return inserted
