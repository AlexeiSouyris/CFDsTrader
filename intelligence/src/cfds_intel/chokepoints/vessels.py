"""Guardado de buques tanque en `vessel_positions` (ADR 0022 fase 2, #1016).

Solo agregar. La retención borra lo de más de `retention_days` con la llave
`SET LOCAL cfds.vessel_retention = 'on'` (el trigger rechaza cualquier otro borrado). El tope de
disco se mide con `pg_total_relation_size` (datos + índices + TOAST).
"""

from collections.abc import Sequence
from datetime import datetime, timedelta

import psycopg

from cfds_intel.chokepoints.ais import VesselPosition


def insert_positions(conn: psycopg.Connection, rows: Sequence[VesselPosition]) -> int:
    """Todo o nada: una transacción por lote. Una fila repetida (mmsi, hora) no se duplica."""
    if not rows:
        return 0
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO vessel_positions
                    (mmsi, imo, name, ship_type, chokepoint_id, lat, lon, sog, cog, draught,
                     destination, available_at)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT vessel_positions_key DO NOTHING
                """,
                (
                    r.mmsi,
                    r.imo,
                    r.name,
                    r.ship_type,
                    r.chokepoint_id,
                    r.lat,
                    r.lon,
                    r.sog,
                    r.cog,
                    r.draught,
                    r.destination,
                    r.available_at,
                ),
            )
            inserted += cur.rowcount
    return inserted


def purge_older_than(conn: psycopg.Connection, days: int, now: datetime) -> int:
    """Borra lo de más de `days` días. Nunca menos de un día (lo frena también el trigger)."""
    if days < 1:
        raise ValueError("la retención es de al menos un día")
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.vessel_retention = 'on'")
        cur.execute(
            "DELETE FROM vessel_positions WHERE available_at < %s", (now - timedelta(days=days),)
        )
        return cur.rowcount


def table_mb(conn: psycopg.Connection) -> float:
    row = conn.execute("SELECT pg_total_relation_size('vessel_positions')").fetchone()
    return (int(row[0]) if row else 0) / (1024 * 1024)
