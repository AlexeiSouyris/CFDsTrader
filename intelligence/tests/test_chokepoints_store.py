"""Guardado de PortWatch en `chokepoint_transit_days` contra PostgreSQL real (ADR 0022, #996).

Necesitan `DATABASE_URL` con las migraciones aplicadas. Los números son inventados. La tabla es de
solo agregar y no se puede limpiar: cada test usa un paso de prueba que ninguna config usa
(`chokepoint9xx`) y días propios de un rango reservado (antes de 1900).
"""

import os
import uuid
from datetime import UTC, date, datetime, timedelta

import psycopg
import pytest

from cfds_intel.chokepoints.portwatch import TransitDay
from cfds_intel.chokepoints.store import insert_days, latest_figures, plan_rows

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg

T0 = datetime(2026, 11, 30, 15, 0, tzinfo=UTC)


@pytest.fixture
def conn() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)


def free_day(conn: psycopg.Connection) -> date:
    """Un día al azar antes de 1900, sin filas del paso de prueba."""
    while True:
        d = date(1000, 1, 1) + timedelta(days=uuid.uuid4().int % 300_000)
        row = conn.execute(
            "SELECT 1 FROM chokepoint_transit_days "
            "WHERE chokepoint_id = 'chokepoint999' AND date = %s",
            (d,),
        ).fetchone()
        if row is None:
            return d


def row(d: date, n: int, at: datetime = T0) -> TransitDay:
    return TransitDay(
        "chokepoint999", "Test Strait", d, n, 100, 2_000_000, at, "https://example.test"
    )


def test_guarda_y_revisa_sin_tocar_la_vieja(conn: psycopg.Connection) -> None:
    d = free_day(conn)
    plan, rep = plan_rows([row(d, 40)], latest_figures(conn, d))
    assert rep.new_days == 1 and insert_days(conn, plan) == 1

    # La misma lectura otra vez: no se repite.
    plan, rep = plan_rows([row(d, 40, T0 + timedelta(days=1))], latest_figures(conn, d))
    assert plan == [] and rep.unchanged == 1

    # Revisión: fila nueva, la vieja queda.
    later = T0 + timedelta(days=7)
    plan, rep = plan_rows([row(d, 43, later)], latest_figures(conn, d))
    assert rep.revisions == 1 and insert_days(conn, plan) == 1
    got = conn.execute(
        "SELECT n_tanker, available_at FROM chokepoint_transit_days "
        "WHERE chokepoint_id = 'chokepoint999' AND date = %s ORDER BY available_at",
        (d,),
    ).fetchall()
    assert got == [(40, T0), (43, later)]
    assert latest_figures(conn, d)[("chokepoint999", d)] == (43, 100, 2_000_000)


def test_misma_hora_no_duplica(conn: psycopg.Connection) -> None:
    d = free_day(conn)
    assert insert_days(conn, [row(d, 1)]) == 1
    assert insert_days(conn, [row(d, 1)]) == 0


def test_solo_agregar(conn: psycopg.Connection) -> None:
    d = free_day(conn)
    insert_days(conn, [row(d, 5)])
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute(
            "UPDATE chokepoint_transit_days SET n_tanker = 6 "
            "WHERE chokepoint_id = 'chokepoint999' AND date = %s",
            (d,),
        )
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute(
            "DELETE FROM chokepoint_transit_days "
            "WHERE chokepoint_id = 'chokepoint999' AND date = %s",
            (d,),
        )


def test_no_se_lee_un_dia_antes_de_que_termine(conn: psycopg.Connection) -> None:
    d = free_day(conn)
    same_day = datetime(d.year, d.month, d.day, 12, tzinfo=UTC)
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_days(conn, [row(d, 5, same_day)])


def test_cifras_negativas_no_entran(conn: psycopg.Connection) -> None:
    d = free_day(conn)
    with pytest.raises(psycopg.errors.CheckViolation):
        insert_days(conn, [row(d, -1)])
