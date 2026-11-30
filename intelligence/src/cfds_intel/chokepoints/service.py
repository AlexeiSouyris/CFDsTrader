"""Servicio de AISStream que corre siempre (ADR 0022 fase 2, #1016).

`serve` se conecta, se suscribe y guarda cada `flush_secs` lo que juntó el `Tracker`. Ante un corte
(red, cierre del servidor, error de AISStream) guarda lo pendiente, espera y se reconecta, con
espera creciente entre `reconnect_min_secs` y `reconnect_max_secs`. Pasado `max_table_mb`, deja de
guardar y lo dice en el log (una vez por hora) hasta que la retención libere lugar. La retención
corre cada `purge_every_minutes`. Lo corre launchd (`com.cfdstrader.ais`), que lo vuelve a
levantar si el proceso muere.
"""

import asyncio
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from typing import Protocol

import psycopg

from cfds_intel.chokepoints.ais import Clock, Connect, Tracker, VesselPosition, redact, subscription
from cfds_intel.chokepoints.config import ChokepointsConfig
from cfds_intel.chokepoints.vessels import insert_positions, purge_older_than, table_mb

MAX_PENDING = 50_000

Log = Callable[[str], None]


class Sink(Protocol):
    def save(self, rows: list[VesselPosition], now: datetime) -> int: ...


@dataclass
class DbSink:
    """Guarda en PostgreSQL con tope de disco y retención. Se reconecta si la base se cae."""

    cfg: ChokepointsConfig
    connect: Callable[[], psycopg.Connection]
    log: Log
    conn: psycopg.Connection | None = None
    last_purge: datetime | None = None
    last_cap_log: datetime | None = None
    stats: dict[str, int] = field(default_factory=lambda: {"saved": 0, "purged": 0, "dropped": 0})

    def _db(self) -> psycopg.Connection:
        if self.conn is None or self.conn.closed:
            self.conn = self.connect()
        return self.conn

    def save(self, rows: list[VesselPosition], now: datetime) -> int:
        conn = self._db()
        a = self.cfg.ais
        if self.last_purge is None or now - self.last_purge >= timedelta(
            minutes=a.purge_every_minutes
        ):
            n = purge_older_than(conn, a.retention_days, now)
            self.stats["purged"] += n
            self.last_purge = now
            if n:
                self.log(
                    f"ais: retención, {n} posiciones de más de {a.retention_days} días borradas"
                )
        if not rows:
            return 0
        size = table_mb(conn)
        if size >= a.max_table_mb:
            self.stats["dropped"] += len(rows)
            if self.last_cap_log is None or now - self.last_cap_log >= timedelta(hours=1):
                self.log(
                    f"⚠️  ais: vessel_positions ocupa {size:.0f} MB (tope {a.max_table_mb} MB): "
                    "no se guarda hasta que la retención libere lugar"
                )
                self.last_cap_log = now
            return 0
        n = insert_positions(conn, rows)
        self.stats["saved"] += n
        return n


async def serve(
    cfg: ChokepointsConfig,
    key: str,
    connect: Connect,
    sink: Sink,
    now: Clock,
    log: Log = print,
    sleep: Callable[[float], Awaitable[None]] = asyncio.sleep,
    max_sessions: int | None = None,
) -> Tracker:
    """Corre hasta que lo frenen (o `max_sessions` conexiones, para los tests)."""
    a = cfg.ais
    tracker = Tracker(cfg)
    loop = asyncio.get_running_loop()
    backoff = float(a.reconnect_min_secs)
    sessions = 0

    def flush() -> None:
        rows = tracker.drain()
        try:
            sink.save(rows, now())
        except (psycopg.Error, OSError) as e:
            log(f"⚠️  ais: no se pudo guardar ({type(e).__name__}: {e}); se reintenta")
            tracker.pending[:0] = rows[-MAX_PENDING:]
            if isinstance(sink, DbSink) and sink.conn is not None:
                sink.conn.close()

    while max_sessions is None or sessions < max_sessions:
        sessions += 1
        try:
            async with connect(a.url) as ws:
                await ws.send(subscription(cfg, key))
                log("ais: conectado y suscripto")
                last_flush = loop.time()
                while True:
                    left = max(0.0, a.flush_secs - (loop.time() - last_flush))
                    try:
                        raw = await asyncio.wait_for(ws.recv(), timeout=left)
                    except TimeoutError:
                        raw = None
                    if raw is not None:
                        tracker.feed(raw, now())
                        backoff = float(a.reconnect_min_secs)
                    if loop.time() - last_flush >= a.flush_secs:
                        flush()
                        last_flush = loop.time()
        except asyncio.CancelledError:
            flush()
            raise
        except Exception as e:  # cualquier corte: se guarda lo pendiente y se reconecta
            log(
                f"⚠️  ais: corte ({type(e).__name__}: {redact(str(e), key)}); "
                f"reconecta en {backoff:.0f} s"
            )
        flush()
        if max_sessions is not None and sessions >= max_sessions:
            break
        await sleep(backoff)
        backoff = min(backoff * 2, float(a.reconnect_max_secs))
    return tracker
