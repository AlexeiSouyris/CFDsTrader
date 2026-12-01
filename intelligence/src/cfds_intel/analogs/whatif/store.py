"""Guardado del informe de ¿Y si…? en `whatif_reports` (#1041). Solo agregar: si el último informe
es igual (sin contar `computed_at`), no se repite."""

from typing import Any

import psycopg
from psycopg.types.json import Jsonb


def _without_time(doc: dict[str, Any]) -> dict[str, Any]:
    return {k: v for k, v in doc.items() if k != "computed_at"}


def insert_report(conn: psycopg.Connection, doc: dict[str, Any]) -> bool:
    """`True` si se guardó; `False` si el último ya era igual."""
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SELECT document FROM whatif_reports ORDER BY id DESC LIMIT 1")
        last = cur.fetchone()
        if last is not None and _without_time(last[0]) == _without_time(doc):
            return False
        cur.execute(
            "INSERT INTO whatif_reports (config_version, computed_at, document) "
            "VALUES (%s, %s, %s)",
            (doc["config_version"], doc["computed_at"], Jsonb(doc)),
        )
    return True
