"""GDELT 2.0 contra PostgreSQL real (ADR 0020, #876): guardado, solo agregar, ciclo y carga.

Necesitan `DATABASE_URL` con las migraciones aplicadas (en CI, el job de integración). Los datos son
inventados y van en el año 2001, reservado a los tests: GDELT 2.0 empieza en 2015.
"""

import os
from dataclasses import replace
from datetime import UTC, datetime, timedelta

import psycopg
import pytest
from gdelt_fixtures import (
    CFG,
    FakeServer,
    event_row,
    fixed,
    gkg_row,
    listing_line,
    ticking,
    zipped,
)

from cfds_intel.gdelt.ingest import fetch_file, run_backfill, run_cycle
from cfds_intel.gdelt.parse import file_name, parse_listing
from cfds_intel.gdelt.store import save_file

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

TEST_FIRST = datetime(2001, 1, 1, tzinfo=UTC)
TEST_LAST = datetime(2001, 12, 31, tzinfo=UTC)
# Ids propios de los tests, lejos de los reales.
EVENT_ID_BASE = 9_000_000_000_000


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def free_slot(conn: psycopg.Connection) -> datetime:
    """Un lote propio de este test, 3 días después del último usado en el año reservado (las
    tablas son de solo agregar y no se pueden limpiar)."""
    row = conn.execute(
        "SELECT max(batch_at) FROM gdelt_batches WHERE batch_at BETWEEN %s AND %s",
        (TEST_FIRST, TEST_LAST),
    ).fetchone()
    last = None if row is None else row[0]
    start = TEST_FIRST + timedelta(days=2) if last is None else last + timedelta(days=3)
    slot = start.replace(hour=12, minute=0, second=0, microsecond=0)
    assert slot <= TEST_LAST, "se agotó el año de prueba: recreá la base de tests"
    return slot


def event_id(slot: datetime, n: int) -> int:
    return EVENT_ID_BASE + int(slot.timestamp()) // 60 * 10 + n


def serve_batch(
    srv: FakeServer, slot: datetime, gkg: bool = True
) -> tuple[list[str], dict[str, bytes]]:
    bodies = {
        "export": zipped(file_name(slot, "export"), [event_row(slot, event_id(slot, 1))]),
        "gkg": zipped(file_name(slot, "gkg"), [gkg_row(slot, 1), gkg_row(slot, 2)]),
    }
    srv.put(file_name(slot, "export"), bodies["export"], last_modified=slot)
    if gkg:
        srv.put(file_name(slot, "gkg"), bodies["gkg"], last_modified=slot)
    return [listing_line(slot, k, b) for k, b in bodies.items()], bodies


def batches(conn: psycopg.Connection, slot: datetime) -> list[tuple[str, str, int]]:
    return [
        (r[0], r[1], r[2])
        for r in conn.execute(
            "SELECT file_kind, status, rows_saved FROM gdelt_batches WHERE batch_at = %s "
            "ORDER BY retrieved_at, file_kind",
            (slot,),
        )
    ]


def test_save_is_append_only_and_never_overwrites(conn: psycopg.Connection) -> None:
    slot = free_slot(conn)
    srv = FakeServer()
    lines, _ = serve_batch(srv, slot)
    (_, listed) = parse_listing("\n".join(lines))
    now = slot + timedelta(minutes=20)
    first = fetch_file(srv.http(), CFG, slot, "gkg", listed, fixed(now))
    assert save_file(conn, first.record, first.articles).rows_saved == 2
    again = fetch_file(srv.http(), CFG, slot, "gkg", listed, fixed(now + timedelta(hours=1)))
    assert save_file(conn, again.record, again.articles).rows_saved == 0
    assert batches(conn, slot) == [("gkg", "ok", 2), ("gkg", "ok", 0)]
    # La nota guardada conserva su primera hora de bajada.
    got = conn.execute(
        "SELECT retrieved_at, title FROM gdelt_articles WHERE gkg_record_id = %s",
        (first.articles[0].gkg_record_id,),
    ).fetchone()
    assert got == (now, "Fed holds rates & signals patience")
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("UPDATE gdelt_articles SET title = 'x' WHERE batch_at = %s", (slot,))
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM gdelt_batches WHERE batch_at = %s", (slot,))


def test_cycle_records_gap_and_fills_it_later(conn: psycopg.Connection) -> None:
    slot = free_slot(conn)
    cfg = replace(CFG, backlog_hours=1, max_backlog_per_cycle=8)
    srv = FakeServer()
    lines, bodies = serve_batch(srv, slot, gkg=False)  # el GKG todavía da 404
    srv.put("lastupdate.txt", "\n".join(lines).encode(), content_type="text/plain")
    r1 = run_cycle(conn, srv.http(cfg), cfg, ticking(slot + timedelta(minutes=6)))
    assert r1.blocked is None
    assert batches(conn, slot) == [("export", "ok", 1), ("gkg", "missing", 0)]

    # Ciclo siguiente: el lote nuevo y el hueco, que ya se puede bajar.
    nxt = slot + timedelta(minutes=15)
    lines2, _ = serve_batch(srv, nxt)
    srv.put(file_name(slot, "gkg"), bodies["gkg"], last_modified=slot + timedelta(minutes=25))
    srv.put("lastupdate.txt", "\n".join(lines2).encode(), content_type="text/plain")
    srv.put("masterfilelist.txt", "\n".join(lines + lines2).encode(), content_type="text/plain")
    srv.calls.clear()
    run_cycle(conn, srv.http(cfg), cfg, ticking(nxt + timedelta(minutes=6)))
    assert batches(conn, slot)[-1] == ("gkg", "ok", 2)
    assert batches(conn, nxt) == [("export", "ok", 1), ("gkg", "ok", 2)]
    # El hueco vale desde que apareció (su Last-Modified), no desde la hora del lote.
    avail = conn.execute(
        "SELECT DISTINCT available_at FROM gdelt_articles WHERE batch_at = %s", (slot,)
    ).fetchall()
    assert avail == [(slot + timedelta(minutes=25),)]
    assert "masterfilelist.txt" in srv.calls
    # Ningún archivo se pidió dos veces en el mismo ciclo.
    assert len(srv.calls) == len(set(srv.calls))


def test_cycle_blocked_writes_ops_event(conn: psycopg.Connection) -> None:
    slot = free_slot(conn)
    srv = FakeServer()
    srv.put("lastupdate.txt", b"", status=429, content_type="text/plain")
    now = slot + timedelta(minutes=6)
    report = run_cycle(conn, srv.http(), CFG, fixed(now))
    assert report.blocked is not None
    assert srv.calls == ["lastupdate.txt"]
    row = conn.execute(
        "SELECT level, fields->>'status' FROM ops_events "
        "WHERE target = 'gdelt' AND event = 'gdelt_blocked' AND ts = %s",
        (now,),
    ).fetchone()
    assert row == ("error", "429")
    # Para que el próximo test use otro lote.
    conn.execute(
        "INSERT INTO gdelt_batches (batch_at, file_kind, url, retrieved_at, status, rows_read, "
        "rows_saved) VALUES (%s, 'export', %s, %s, 'blocked', 0, 0)",
        (slot, CFG.base_url + "lastupdate.txt", now),
    )


def test_backfill_loads_listed_and_marks_gaps(conn: psycopg.Connection) -> None:
    slot = free_slot(conn)
    srv = FakeServer()
    lines, _ = serve_batch(srv, slot)
    srv.put("masterfilelist.txt", "\n".join(lines).encode(), content_type="text/plain")
    now = slot + timedelta(minutes=20)
    report = run_backfill(conn, srv.http(), CFG, ticking(now), days=1)
    assert report.blocked is None
    assert batches(conn, slot) == [("export", "ok", 1), ("gkg", "ok", 2)]
    # Lo que no figura en la lista queda como hueco, sin pedirlo.
    assert srv.calls == ["masterfilelist.txt", file_name(slot, "export"), file_name(slot, "gkg")]
    gaps = conn.execute(
        "SELECT count(*) FROM gdelt_batches WHERE status = 'missing' AND batch_at >= %s "
        "AND batch_at < %s",
        (slot - timedelta(days=1), slot),
    ).fetchone()
    assert gaps is not None and gaps[0] == 2 * 95
    # Correrla otra vez no vuelve a bajar lo ya guardado.
    srv.calls.clear()
    run_backfill(conn, srv.http(), CFG, ticking(now + timedelta(hours=1)), days=1)
    assert file_name(slot, "gkg") not in srv.calls
