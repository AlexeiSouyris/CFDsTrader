"""Guardado en `gdelt_articles`, `gdelt_events` y `gdelt_batches` (ADR 0020 §6).

Las tres tablas son de solo agregar. Una nota o un evento ya guardados no se pisan (`ON CONFLICT
DO NOTHING`): si GDELT vuelve a publicar un lote, lo guardado no cambia (§3.7). Cada archivo se
guarda en una transacción: sus filas y su fila de `gdelt_batches`, todo o nada.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime

import psycopg
from psycopg.types.json import Jsonb

from cfds_intel.gdelt.parse import GdeltArticle, GdeltEvent


@dataclass(frozen=True)
class BatchRecord:
    """Un documento de `gdelt_batch.v1`."""

    batch_at: datetime
    file_kind: str
    url: str
    expected_size: int | None
    expected_md5: str | None
    last_modified: datetime | None
    retrieved_at: datetime
    available_at: datetime | None
    status: str
    http_status: int | None
    rows_read: int
    rows_saved: int
    detail: str | None


_ARTICLE_SQL = """
INSERT INTO gdelt_articles (
    gkg_record_id, batch_at, available_at, retrieved_at, source_domain, url, title, translated,
    themes, countries, tone, tone_positive, tone_negative, tone_polarity, word_count
) VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
ON CONFLICT (gkg_record_id) DO NOTHING
"""

_EVENT_SQL = """
INSERT INTO gdelt_events (
    global_event_id, batch_at, available_at, retrieved_at, event_date, event_code,
    event_base_code, event_root_code, quad_class, goldstein_scale, num_mentions, num_sources,
    num_articles, avg_tone, actor1_country_code, actor1_type1_code, actor2_country_code,
    actor2_type1_code, action_country_code, source_url
) VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
ON CONFLICT (global_event_id) DO NOTHING
"""

_BATCH_SQL = """
INSERT INTO gdelt_batches (
    batch_at, file_kind, url, expected_size, expected_md5, last_modified, retrieved_at,
    available_at, status, http_status, rows_read, rows_saved, detail
) VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
"""


def _article_params(a: GdeltArticle) -> tuple[object, ...]:
    return (
        a.gkg_record_id, a.batch_at, a.available_at, a.retrieved_at, a.source_domain, a.url,
        a.title, a.translated, list(a.themes), list(a.countries), a.tone, a.tone_positive,
        a.tone_negative, a.tone_polarity, a.word_count,
    )  # fmt: skip


def _event_params(e: GdeltEvent) -> tuple[object, ...]:
    return (
        e.global_event_id, e.batch_at, e.available_at, e.retrieved_at, e.event_date, e.event_code,
        e.event_base_code, e.event_root_code, e.quad_class, e.goldstein_scale, e.num_mentions,
        e.num_sources, e.num_articles, e.avg_tone, e.actor1_country_code, e.actor1_type1_code,
        e.actor2_country_code, e.actor2_type1_code, e.action_country_code, e.source_url,
    )  # fmt: skip


def _insert_each(
    cur: psycopg.Cursor[tuple[object, ...]], sql: str, rows: Sequence[tuple[object, ...]]
) -> int:
    saved = 0
    for params in rows:
        cur.execute(sql, params)
        saved += max(cur.rowcount, 0)
    return saved


def save_file(
    conn: psycopg.Connection,
    record: BatchRecord,
    articles: Sequence[GdeltArticle] = (),
    events: Sequence[GdeltEvent] = (),
) -> BatchRecord:
    """Guarda las filas y el registro del archivo con `rows_saved` real. Devuelve el registro."""
    with conn.transaction(), conn.cursor() as cur:
        saved = _insert_each(cur, _ARTICLE_SQL, [_article_params(a) for a in articles])
        saved += _insert_each(cur, _EVENT_SQL, [_event_params(e) for e in events])
        final = BatchRecord(**{**record.__dict__, "rows_saved": saved})
        cur.execute(
            _BATCH_SQL,
            (
                final.batch_at, final.file_kind, final.url, final.expected_size,
                final.expected_md5, final.last_modified, final.retrieved_at, final.available_at,
                final.status, final.http_status, final.rows_read, final.rows_saved, final.detail,
            ),
        )  # fmt: skip
    return final


@dataclass(frozen=True)
class FileState:
    ok: bool
    attempts: int


def file_states(conn: psycopg.Connection, since: datetime) -> dict[tuple[datetime, str], FileState]:
    """Por (lote, tipo) desde `since`: si ya hay un intento bueno y cuántos intentos hubo."""
    rows = conn.execute(
        """
        SELECT batch_at, file_kind, bool_or(status = 'ok'), count(*)
        FROM gdelt_batches WHERE batch_at >= %s GROUP BY batch_at, file_kind
        """,
        (since,),
    ).fetchall()
    return {(r[0], r[1]): FileState(bool(r[2]), int(r[3])) for r in rows}


def first_batch(conn: psycopg.Connection) -> datetime | None:
    row = conn.execute("SELECT min(batch_at) FROM gdelt_batches").fetchone()
    return None if row is None else row[0]


def tables_size_bytes(conn: psycopg.Connection) -> int:
    row = conn.execute(
        """
        SELECT coalesce(sum(pg_total_relation_size(c)), 0)::bigint
        FROM unnest(ARRAY['gdelt_articles', 'gdelt_events', 'gdelt_batches']::regclass[]) AS c
        """
    ).fetchone()
    return 0 if row is None else int(row[0])


def insert_ops_event(
    conn: psycopg.Connection, ts: datetime, level: str, event: str, fields: dict[str, object]
) -> None:
    """Un aviso en `ops_events` (contrato `ops_event.v1`, target `gdelt`)."""
    with conn.transaction():
        conn.execute(
            "INSERT INTO ops_events (ts, level, target, event, fields) VALUES (%s, %s, %s, %s, %s)",
            (ts, level, "gdelt", event, Jsonb(fields)),
        )
