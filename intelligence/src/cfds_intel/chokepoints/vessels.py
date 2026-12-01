"""Guardado de buques en `ais_positions`, `ais_vessel_statics` y `chokepoint_ais_status`
(ADR 0022 fase 2, #1016, #1032).

Solo agregar. La retención y el submuestreo borran con la llave
`SET LOCAL cfds.ais_retention = 'on'` (el trigger rechaza cualquier otro borrado y lo de menos de un
día). El tope de disco se mide con `pg_total_relation_size` (datos + índices + TOAST).
"""

from collections import defaultdict
from collections.abc import Sequence
from datetime import datetime, timedelta

import psycopg

from cfds_intel.chokepoints.ais import AisPosition, Static
from cfds_intel.chokepoints.status import ChokepointStatus

TABLES = ("ais_positions", "ais_vessel_statics", "chokepoint_ais_status")


def insert_positions(conn: psycopg.Connection, rows: Sequence[AisPosition]) -> int:
    """Todo o nada: una transacción por lote. Una fila repetida (mmsi, hora) no se duplica."""
    if not rows:
        return 0
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO ais_positions
                    (mmsi, ship_type, zone_id, chokepoint_id, lat, lon, sog, cog, heading,
                     nav_status, available_at, source)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT ais_positions_key DO NOTHING
                """,
                (
                    r.mmsi,
                    r.ship_type,
                    r.zone_id,
                    r.chokepoint_id,
                    r.lat,
                    r.lon,
                    r.sog,
                    r.cog,
                    r.heading,
                    r.nav_status,
                    r.available_at,
                    r.source,
                ),
            )
            inserted += cur.rowcount
    return inserted


def insert_statics(conn: psycopg.Connection, rows: Sequence[Static]) -> int:
    if not rows:
        return 0
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO ais_vessel_statics
                    (mmsi, imo, name, ship_type, length_m, beam_m, draught, destination, eta,
                     category, confidence, basis, available_at, source)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT ais_vessel_statics_key DO NOTHING
                """,
                (
                    r.mmsi,
                    r.imo,
                    r.name,
                    r.ship_type,
                    r.length_m,
                    r.beam_m,
                    r.draught,
                    r.destination,
                    r.eta,
                    r.category,
                    r.confidence,
                    r.basis,
                    r.available_at,
                    r.source,
                ),
            )
            inserted += cur.rowcount
    return inserted


def insert_status(conn: psycopg.Connection, rows: Sequence[ChokepointStatus]) -> int:
    if not rows:
        return 0
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO chokepoint_ais_status
                    (chokepoint_id, computed_at, window_hours, n_recent, baseline_windows,
                     baseline_median, baseline_min, baseline_max, share_as_low, ratio, coverage,
                     state, reason, feed_last_message_at, feed_down_since, source)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT chokepoint_ais_status_key DO NOTHING
                """,
                (
                    r.chokepoint_id,
                    r.computed_at,
                    r.window_hours,
                    r.n_recent,
                    r.baseline_windows,
                    r.baseline_median,
                    r.baseline_min,
                    r.baseline_max,
                    r.share_as_low,
                    r.ratio,
                    r.coverage,
                    r.state,
                    r.reason,
                    r.feed_last_message_at,
                    r.feed_down_since,
                    r.source,
                ),
            )
            inserted += cur.rowcount
    return inserted


def purge_older_than(conn: psycopg.Connection, days: int, now: datetime) -> int:
    """Borra de las tres tablas lo de más de `days` días. Nunca menos de un día."""
    if days < 1:
        raise ValueError("la retención es de al menos un día")
    cut = now - timedelta(days=days)
    n = 0
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.ais_retention = 'on'")
        cur.execute("DELETE FROM ais_positions WHERE available_at < %s", (cut,))
        n += cur.rowcount
        cur.execute("DELETE FROM ais_vessel_statics WHERE available_at < %s", (cut,))
        n += cur.rowcount
        cur.execute("DELETE FROM chokepoint_ais_status WHERE computed_at < %s", (cut,))
        n += cur.rowcount
    return n


def downsample(conn: psycopg.Connection, after_days: int, minutes: int, now: datetime) -> int:
    """Pasados `after_days`, deja la primera posición de cada buque en cada tramo de `minutes`.
    Mira solo los 2 días anteriores al corte (corre seguido: lo de antes ya quedó raleado)."""
    if after_days < 1:
        raise ValueError("el submuestreo empieza después de al menos un día")
    cut = now - timedelta(days=after_days)
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.ais_retention = 'on'")
        cur.execute(
            """
            DELETE FROM ais_positions p
            USING (
                SELECT mmsi, available_at FROM (
                    SELECT mmsi, available_at, row_number() OVER (
                        PARTITION BY mmsi,
                            date_bin(make_interval(mins => %s), available_at, 'epoch'::timestamptz)
                        ORDER BY available_at) AS rn
                    FROM ais_positions
                    WHERE available_at < %s AND available_at >= %s
                ) s WHERE rn > 1
            ) d
            WHERE p.mmsi = d.mmsi AND p.available_at = d.available_at
            """,
            (minutes, cut, cut - timedelta(days=2)),
        )
        return cur.rowcount


def table_mb(conn: psycopg.Connection) -> float:
    row = conn.execute(
        "SELECT pg_total_relation_size('ais_positions')"
        " + pg_total_relation_size('ais_vessel_statics')"
    ).fetchone()
    return (int(row[0]) if row else 0) / (1024 * 1024)


def status_inputs(
    conn: psycopg.Connection,
    now: datetime,
    days: int,
    min_knots: float,
    source: str = "aisstream",
) -> tuple[dict[str, dict[int, list[tuple[int, str]]]], set[int]]:
    """Lo que necesita `status.compute` para todos los pasos: por paso, {día: [(hora hacia
    atrás, mmsi)]} de buques en movimiento; y las horas hacia atrás con algún dato de la fuente.
    Solo filas de `source`: no se mezcla la línea base de dos fuentes (ADR 0025)."""
    since = now - timedelta(days=days + 1)
    hits: dict[str, dict[int, list[tuple[int, str]]]] = defaultdict(lambda: defaultdict(list))
    with conn.cursor() as cur:
        cur.execute(
            """
            SELECT DISTINCT chokepoint_id,
                   floor(extract(epoch FROM (%s - available_at)) / 3600)::int AS h, mmsi
            FROM ais_positions
            WHERE chokepoint_id IS NOT NULL AND available_at > %s AND available_at <= %s
              AND sog >= %s AND source = %s
            """,
            (now, since, now, min_knots, source),
        )
        for cid, h, mmsi in cur.fetchall():
            hits[cid][int(h) // 24].append((int(h), mmsi))
        cur.execute(
            """
            SELECT DISTINCT floor(extract(epoch FROM (%s - available_at)) / 3600)::int
            FROM ais_positions WHERE available_at > %s AND available_at <= %s AND source = %s
            """,
            (now, since, now, source),
        )
        covered = {int(r[0]) for r in cur.fetchall()}
    return {k: dict(v) for k, v in hits.items()}, covered
