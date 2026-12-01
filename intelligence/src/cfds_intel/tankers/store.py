"""Lectura de las tablas AIS y guardado en `tanker_estimates` y `sanctioned_vessels` (#1048).

Solo agregar. La retención de `tanker_estimates` borra con la llave
`SET LOCAL cfds.tanker_retention = 'on'`; el trigger rechaza cualquier otro borrado.
"""

from collections import defaultdict
from collections.abc import Sequence
from dataclasses import astuple
from datetime import datetime, timedelta

import psycopg

from cfds_intel.tankers.config import TankersConfig
from cfds_intel.tankers.sanctions import SanctionedVessel
from cfds_intel.tankers.snapshot import EstimateRow, Position, VesselInput

LIST_SOURCE = "ofac_sdn"


def load_vessels(conn: psycopg.Connection, now: datetime, cfg: TankersConfig) -> list[VesselInput]:
    """Los buques tanque con su última fila estática (≤ now), su historia de calado y sus
    posiciones de los últimos `lookback_days`."""
    since = now - timedelta(days=cfg.snapshot.lookback_days)
    statics = conn.execute(
        """
        SELECT mmsi, imo, name, category, length_m, beam_m, draught FROM (
            SELECT DISTINCT ON (mmsi) * FROM ais_vessel_statics
            WHERE available_at <= %s ORDER BY mmsi, available_at DESC
        ) s WHERE category = ANY(%s)
        """,
        (now, list(cfg.snapshot.categories)),
    ).fetchall()
    if not statics:
        return []
    mmsis = [r[0] for r in statics]
    draughts: dict[str, list[tuple[datetime, float]]] = defaultdict(list)
    for m, at, d in conn.execute(
        """
        SELECT mmsi, available_at, draught FROM ais_vessel_statics
        WHERE mmsi = ANY(%s) AND available_at > %s AND available_at <= %s AND draught IS NOT NULL
        """,
        (mmsis, since, now),
    ).fetchall():
        draughts[m].append((at, float(d)))
    positions: dict[str, list[Position]] = defaultdict(list)
    for m, at, lat, lon, zone, sog, nav in conn.execute(
        """
        SELECT mmsi, available_at, lat, lon, zone_id, sog, nav_status FROM ais_positions
        WHERE mmsi = ANY(%s) AND available_at > %s AND available_at <= %s
        """,
        (mmsis, since, now),
    ).fetchall():
        positions[m].append(Position(at, lat, lon, zone, None if sog is None else float(sog), nav))
    return [
        VesselInput(
            mmsi=m,
            imo=imo,
            name=name,
            category=cat,
            length_m=None if length is None else float(length),
            beam_m=None if beam is None else float(beam),
            draught=None if d is None else float(d),
            draughts=draughts.get(m, []),
            positions=positions.get(m, []),
        )
        for m, imo, name, cat, length, beam, d in statics
        if m in positions
    ]


def latest_sanctions(
    conn: psycopg.Connection, now: datetime
) -> tuple[list[SanctionedVessel], datetime | None]:
    """La última lista publicada hasta `now` (vacía si nunca se leyó)."""
    row = conn.execute(
        "SELECT max(available_at) FROM sanctioned_vessels WHERE list_source = %s"
        " AND available_at <= %s",
        (LIST_SOURCE, now),
    ).fetchone()
    at = row[0] if row else None
    if at is None:
        return [], None
    rows = conn.execute(
        """
        SELECT ent_num, name, programs, vessel_type, imo, mmsi FROM sanctioned_vessels
        WHERE list_source = %s AND available_at = %s
        """,
        (LIST_SOURCE, at),
    ).fetchall()
    return [
        SanctionedVessel(e, n, tuple(p for p in progs.split(", ") if p), vt, imo, mmsi)
        for e, n, progs, vt, imo, mmsi in rows
    ], at


def insert_sanctions(
    conn: psycopg.Connection,
    vessels: Sequence[SanctionedVessel],
    available_at: datetime,
    retrieved_at: datetime,
) -> int:
    """Guarda una publicación de la lista. Si esa publicación ya estaba, no repite nada."""
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for v in vessels:
            cur.execute(
                """
                INSERT INTO sanctioned_vessels
                    (list_source, available_at, retrieved_at, ent_num, name, programs,
                     vessel_type, imo, mmsi)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT sanctioned_vessels_key DO NOTHING
                """,
                (
                    LIST_SOURCE,
                    available_at,
                    retrieved_at,
                    v.ent_num,
                    v.name,
                    ", ".join(v.programs)[:200],
                    None if v.vessel_type is None else v.vessel_type[:80],
                    v.imo,
                    v.mmsi,
                ),
            )
            inserted += cur.rowcount
    return inserted


def insert_estimates(conn: psycopg.Connection, rows: Sequence[EstimateRow]) -> int:
    if not rows:
        return 0
    inserted = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO tanker_estimates
                    (mmsi, computed_at, imo, name, category, lat, lon, zone_id, position_at,
                     draught, load_state, reason, warning, size_class, deadweight_t,
                     load_fraction, cargo_t, barrels_low, barrels_high, basis, stationary_since,
                     floating_storage, sanction_list_at, sanction_name, sanction_programs)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s,
                        %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT tanker_estimates_key DO NOTHING
                """,
                astuple(r),
            )
            inserted += cur.rowcount
    return inserted


def purge_older_than(conn: psycopg.Connection, days: int, now: datetime) -> int:
    if days < 1:
        raise ValueError("la retención es de al menos un día")
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.tanker_retention = 'on'")
        cur.execute(
            "DELETE FROM tanker_estimates WHERE computed_at < %s", (now - timedelta(days=days),)
        )
        return cur.rowcount
