"""Guardado de ¿Y si…? en `whatif_reports` contra PostgreSQL real (#1041).

Necesitan `DATABASE_URL` con las migraciones aplicadas. En CI corren en el job de integración.
"""

import os
import time
from typing import Any

import psycopg
import pytest

from cfds_intel.analogs.whatif.store import insert_report

# Escribe en PostgreSQL: solo contra una base cfds_test* (guardia en conftest.py, #376).
pytestmark = pytest.mark.pg


def doc(tag: str) -> dict[str, Any]:
    return {
        "config_version": 1,
        "computed_at": "2026-12-01T12:00:00Z",
        "horizons": [0],
        "percentiles": [50],
        "min_episodes": 1,
        "min_gap_sessions": 0,
        "out_of_sample": [{"series_id": tag, "start": "2025-11-01T00:00:00Z"}],
        "shocks": [],
    }


def test_insert_skips_identical_and_rejects_update() -> None:
    with psycopg.connect(os.environ["DATABASE_URL"]) as conn:
        d = doc(f"t{time.time_ns()}")
        assert insert_report(conn, d)
        assert not insert_report(conn, {**d, "computed_at": "2026-12-02T12:00:00Z"})
        assert insert_report(conn, {**d, "min_episodes": 2})
        with pytest.raises(psycopg.errors.RaiseException), conn.transaction():
            conn.execute("UPDATE whatif_reports SET config_version = 2")
