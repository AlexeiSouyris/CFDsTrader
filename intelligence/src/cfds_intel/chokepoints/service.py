"""Servicio de AISStream que corre siempre (ADR 0022 fase 2, #1016, #1032).

`serve` se conecta, se suscribe y guarda cada `flush_secs` lo que juntó el `Tracker` (posiciones y
datos estáticos nuevos). Ante un corte (red, cierre del servidor, error de AISStream, demora del
handshake) guarda lo pendiente, espera y se reconecta, con espera creciente entre
`reconnect_min_secs` y `reconnect_max_secs`. Aparte, cada `[ais.status] every_minutes` calcula el
estado de cada paso, también con la fuente caída (así queda escrito «sin datos: fuente caída» y
desde cuándo). Pasado `max_table_mb`, deja de guardar posiciones y lo dice en el log (una vez por
hora) hasta que la retención libere lugar. Retención y submuestreo cada `purge_every_minutes`. Lo
corre launchd (`com.cfdstrader.ais`), que lo vuelve a levantar si el proceso muere.
"""

import asyncio
import contextlib
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from typing import Protocol

import psycopg

from cfds_intel.chokepoints.ais import (
    AisPosition,
    Clock,
    Connect,
    Static,
    Tracker,
    redact,
    subscription,
)
from cfds_intel.chokepoints.config import ChokepointsConfig
from cfds_intel.chokepoints.status import Feed, compute
from cfds_intel.chokepoints.vessels import (
    downsample,
    insert_positions,
    insert_statics,
    insert_status,
    purge_older_than,
    status_inputs,
    table_mb,
)

MAX_PENDING = 50_000

Log = Callable[[str], None]


class Sink(Protocol):
    def save(self, rows: list[AisPosition], statics: list[Static], now: datetime) -> int: ...
    def status(self, now: datetime, feed: Feed) -> None: ...


@dataclass
class DbSink:
    """Guarda en PostgreSQL con tope de disco, retención y submuestreo. Se reconecta si la base
    se cae."""

    cfg: ChokepointsConfig
    connect: Callable[[], psycopg.Connection]
    log: Log
    conn: psycopg.Connection | None = None
    last_purge: datetime | None = None
    last_cap_log: datetime | None = None
    last_states: dict[str, str] = field(default_factory=dict)
    stats: dict[str, int] = field(
        default_factory=lambda: {"saved": 0, "statics": 0, "purged": 0, "dropped": 0}
    )

    def _db(self) -> psycopg.Connection:
        if self.conn is None or self.conn.closed:
            self.conn = self.connect()
        return self.conn

    def save(self, rows: list[AisPosition], statics: list[Static], now: datetime) -> int:
        conn = self._db()
        a = self.cfg.ais
        if self.last_purge is None or now - self.last_purge >= timedelta(
            minutes=a.purge_every_minutes
        ):
            n = purge_older_than(conn, a.retention_days, now)
            m = downsample(conn, a.downsample_after_days, a.downsample_minutes, now)
            self.stats["purged"] += n + m
            self.last_purge = now
            if n or m:
                self.log(
                    f"ais: retención {n} filas de más de {a.retention_days} días; submuestreo "
                    f"{m} posiciones de más de {a.downsample_after_days} días; "
                    f"tablas {table_mb(conn):.0f} MB"
                )
        self.stats["statics"] += insert_statics(conn, statics)
        if not rows:
            return 0
        size = table_mb(conn)
        if size >= a.max_table_mb:
            self.stats["dropped"] += len(rows)
            if self.last_cap_log is None or now - self.last_cap_log >= timedelta(hours=1):
                self.log(
                    f"⚠️  ais: las tablas AIS ocupan {size:.0f} MB (tope {a.max_table_mb} MB): "
                    "no se guarda hasta que la retención libere lugar"
                )
                self.last_cap_log = now
            return 0
        n = insert_positions(conn, rows)
        self.stats["saved"] += n
        return n

    def status(self, now: datetime, feed: Feed) -> None:
        conn = self._db()
        s = self.cfg.ais.status
        hits, covered = status_inputs(conn, now, s.baseline_days, s.min_moving_knots)
        rows = [
            compute(s, self.cfg.ais.stale_minutes, c.id, now, hits.get(c.id, {}), covered, feed)
            for c in self.cfg.chokepoints
        ]
        insert_status(conn, rows)
        for r in rows:
            if self.last_states.get(r.chokepoint_id) not in (None, r.state):
                self.log(
                    f"ais: {r.chokepoint_id} pasó de {self.last_states[r.chokepoint_id]} a "
                    f"{r.state} ({r.n_recent} buques en {r.window_hours} h, mediana "
                    f"{r.baseline_median}; {r.reason or 'sin motivo extra'})"
                )
            self.last_states[r.chokepoint_id] = r.state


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
    down_since: list[datetime | None] = [None]

    def feed() -> Feed:
        return Feed(tracker.last_message_at, down_since[0])

    def flush() -> None:
        rows, statics = tracker.drain(), tracker.drain_statics()
        try:
            sink.save(rows, statics, now())
        except (psycopg.Error, OSError) as e:
            log(f"⚠️  ais: no se pudo guardar ({type(e).__name__}: {e}); se reintenta")
            tracker.pending[:0] = rows[-MAX_PENDING:]
            tracker.pending_statics[:0] = statics[-MAX_PENDING:]
            if isinstance(sink, DbSink) and sink.conn is not None:
                sink.conn.close()

    async def status_loop() -> None:
        while True:
            try:
                sink.status(now(), feed())
            except (psycopg.Error, OSError) as e:
                log(f"⚠️  ais: no se pudo calcular el estado de los pasos ({type(e).__name__})")
            await sleep(a.status.every_minutes * 60)

    status_task = asyncio.create_task(status_loop()) if max_sessions is None else None
    try:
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
                            down_since[0] = None
                        if loop.time() - last_flush >= a.flush_secs:
                            flush()
                            last_flush = loop.time()
            except asyncio.CancelledError:
                flush()
                raise
            except Exception as e:  # cualquier corte: se guarda lo pendiente y se reconecta
                if down_since[0] is None:
                    down_since[0] = now()
                log(
                    f"⚠️  ais: corte ({type(e).__name__}: {redact(str(e), key)}); "
                    f"reconecta en {backoff:.0f} s"
                )
            flush()
            if max_sessions is not None and sessions >= max_sessions:
                break
            await sleep(backoff)
            backoff = min(backoff * 2, float(a.reconnect_max_secs))
    finally:
        if status_task is not None:
            status_task.cancel()
            with contextlib.suppress(asyncio.CancelledError):
                await status_task
    return tracker
