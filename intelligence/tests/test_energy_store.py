"""Guardado de la EIA en `eia_releases` y `eia_weekly_values` contra PostgreSQL real (ADR 0021).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Los números son inventados. Las tablas
son de solo agregar y no se pueden limpiar: cada test usa semanas propias de un rango reservado
(viernes antes de 1900) y una serie de prueba que ninguna config usa.
"""

import os
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from decimal import Decimal

import psycopg
import pytest

from cfds_intel.energy.schedule import Release
from cfds_intel.energy.store import insert_releases, insert_values, latest_values, load_releases
from cfds_intel.energy.values import WeeklyValue

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

TEST_SERIES = "PET.ZZTESTONLY.W"
FIRST_FRIDAY = date(1000, 1, 3)  # viernes (proléptico gregoriano)
LAST_DAY = date(1899, 12, 31)


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def free_week(conn: psycopg.Connection) -> date:
    """Un viernes sin filas en las dos tablas, propio de este test."""
    row = conn.execute(
        """
        SELECT max(d) FROM (
            SELECT max(period_end) AS d FROM eia_releases WHERE period_end <= %s
            UNION ALL
            SELECT max(period_end) FROM eia_weekly_values WHERE period_end <= %s
        ) t
        """,
        (LAST_DAY, LAST_DAY),
    ).fetchone()
    last = None if row is None else row[0]
    week = FIRST_FRIDAY if last is None else last + timedelta(weeks=1)
    assert week.weekday() == 4
    assert week <= LAST_DAY, "se agotó el rango de prueba: recreá la base de tests"
    return week


def at(week: date, days: int, hour: int = 15) -> datetime:
    return datetime.combine(week + timedelta(days=days), datetime.min.time(), UTC) + timedelta(
        hours=hour
    )


def release(week: date, status: str = "scheduled", days: int = 5) -> Release:
    return Release(
        "wpsr",
        week,
        status,
        at(week, days),
        at(week, 0),
        "schedule_standard",
        "https://www.eia.gov/petroleum/supply/weekly/schedule.php",
    )


def value(
    week: date, v: str, vintage: str = "first", released: datetime | None = None
) -> WeeklyValue:
    rel = at(week, 5) if released is None and vintage == "first" else released
    return WeeklyValue(
        TEST_SERIES,
        week,
        Decimal(v),
        "thousand_barrels",
        vintage,
        rel,
        at(week, 6),
        "https://api.eia.gov/v2/seriesid/PET.ZZTESTONLY.W",
    )


def test_releases_are_idempotent_and_reschedules_add_rows(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    first = release(week)
    assert insert_releases(conn, [first]).inserted == 1
    assert insert_releases(conn, [first]).inserted == 0
    moved = release(week, "rescheduled", days=6)
    assert insert_releases(conn, [moved]).inserted == 1
    mine = [r for r in load_releases(conn) if r.period_end == week]
    assert sorted(r.status for r in mine) == ["rescheduled", "scheduled"]


def test_release_must_be_after_its_week_and_on_friday(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_releases(conn, [release(week, days=-1)])
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_releases(conn, [release(week + timedelta(days=1))])


def test_values_first_revised_and_latest(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    assert insert_values(conn, [value(week, "431165.5")]).inserted == 1
    assert insert_values(conn, [value(week, "431165.5")]).inserted == 0
    revised = replace(value(week, "431000", "revised", at(week, 12)), retrieved_at=at(week, 13))
    assert insert_values(conn, [revised]).inserted == 1
    assert latest_values(conn, TEST_SERIES)[week] == Decimal("431000")
    # Un solo primer dato por semana.
    with pytest.raises(psycopg.errors.UniqueViolation):
        insert_values(conn, [value(week, "1")])


def test_value_without_documented_release(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    assert insert_values(conn, [value(week, "350000", "revised", None)]).inserted == 1
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_values(conn, [replace(value(week + timedelta(weeks=1), "1"), released_at=None)])


def test_no_key_and_no_look_ahead_in_table(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    leak = replace(value(week, "1"), source_url="https://api.eia.gov/v2/x?api_key=abc")
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_values(conn, [leak])
    early = replace(value(week, "1"), retrieved_at=at(week, 4))
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_values(conn, [early])


def test_tables_are_append_only(conn: psycopg.Connection) -> None:
    week = free_week(conn)
    insert_releases(conn, [release(week)])
    insert_values(conn, [value(week, "1")])
    with pytest.raises(psycopg.errors.RaiseException, match="solo agregar"):
        conn.execute(
            "UPDATE eia_releases SET status = 'rescheduled' WHERE period_end = %s", (week,)
        )
    with pytest.raises(psycopg.errors.RaiseException, match="solo agregar"):
        conn.execute("DELETE FROM eia_weekly_values WHERE period_end = %s", (week,))
