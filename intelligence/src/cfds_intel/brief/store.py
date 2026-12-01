"""`daily_briefs` (migración 0070, #1122): solo agregar; vale la última versión del día."""

import json
from datetime import date
from typing import Any

import psycopg


def exists(conn: psycopg.Connection[Any], day: date) -> bool:
    row = conn.execute("SELECT 1 FROM daily_briefs WHERE brief_date = %s LIMIT 1", (day,))
    return row.fetchone() is not None


def insert(conn: psycopg.Connection[Any], doc: dict[str, Any]) -> None:
    conn.execute(
        "INSERT INTO daily_briefs (brief_date, generated_at, generator, document) "
        "VALUES (%s, %s, %s, %s::jsonb)",
        (doc["brief_date"], doc["generated_at"], doc["generator"], json.dumps(doc)),
    )
