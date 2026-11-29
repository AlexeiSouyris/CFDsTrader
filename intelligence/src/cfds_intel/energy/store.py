"""Guardado en `eia_releases` y `eia_weekly_values` (ADR 0021 §5). Las dos son de solo agregar:
una fila igual a una guardada no se repite (`ON CONFLICT DO NOTHING` sobre la clave natural)."""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import date
from decimal import Decimal

import psycopg

from cfds_intel.energy.schedule import Release
from cfds_intel.energy.values import WeeklyValue


@dataclass(frozen=True)
class StoreReport:
    inserted: int
    unchanged: int


def insert_releases(conn: psycopg.Connection, rows: Sequence[Release]) -> StoreReport:
    """Todo o nada: una transacción por lote."""
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO eia_releases
                    (report, period_end, status, scheduled_at, published_at, time_rule, source_url)
                VALUES (%s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT eia_releases_key DO NOTHING
                """,
                (
                    r.report,
                    r.period_end,
                    r.status,
                    r.scheduled_at,
                    r.published_at,
                    r.time_rule,
                    r.source_url,
                ),
            )
            inserted += cur.rowcount
    return StoreReport(inserted, len(rows) - inserted)


def load_releases(conn: psycopg.Connection) -> list[Release]:
    return [
        Release(*row)
        for row in conn.execute(
            """
            SELECT report, period_end, status, scheduled_at, published_at, time_rule, source_url
            FROM eia_releases ORDER BY report, period_end, published_at
            """
        ).fetchall()
    ]


def latest_values(conn: psycopg.Connection, series_id: str) -> dict[date, Decimal]:
    """El último valor guardado de cada semana de una serie (por `retrieved_at`)."""
    rows = conn.execute(
        """
        SELECT DISTINCT ON (period_end) period_end, value
        FROM eia_weekly_values WHERE series_id = %s
        ORDER BY period_end, retrieved_at DESC, inserted_at DESC
        """,
        (series_id,),
    ).fetchall()
    return {r[0]: r[1] for r in rows}


def insert_values(conn: psycopg.Connection, rows: Sequence[WeeklyValue]) -> StoreReport:
    """Todo o nada: una transacción por lote."""
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for v in rows:
            cur.execute(
                """
                INSERT INTO eia_weekly_values
                    (series_id, period_end, value, unit, vintage, released_at, retrieved_at,
                     source_url)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT eia_weekly_values_key DO NOTHING
                """,
                (
                    v.series_id,
                    v.period_end,
                    v.value,
                    v.unit,
                    v.vintage,
                    v.released_at,
                    v.retrieved_at,
                    v.source_url,
                ),
            )
            inserted += cur.rowcount
    return StoreReport(inserted, len(rows) - inserted)
