"""Ciclo de 15 minutos y carga histórica de GDELT 2.0 (ADR 0020 §3 y §4).

Cada archivo (Events o GKG de un lote) se baja, se verifica (tamaño y MD5 de la lista oficial), se
descomprime en memoria, se filtra y se guarda con su fila de `gdelt_batches`. Las horas:

```text
batch_at     = hora del nombre del lote (= DATEADDED = prefijo de GKGRECORDID; si no, falla)
available_at = max(batch_at, Last-Modified del archivo)   # sin Last-Modified: la hora de bajada
retrieved_at = cuándo lo bajamos
```

Un lote que falta (404 o fuera de la lista) queda como hueco: nunca se rellena ni se interpola.
Se reintenta en ciclos siguientes; si aparece, vale desde su propio `available_at`.
"""

import hashlib
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import datetime, timedelta

import psycopg

from cfds_intel.gdelt.config import GdeltConfig
from cfds_intel.gdelt.fetch import BlockedError, FetchFailedError, Http
from cfds_intel.gdelt.parse import (
    FILE_KINDS,
    BatchMismatchError,
    GdeltArticle,
    GdeltEvent,
    ListedFile,
    Times,
    UnreadableFileError,
    file_name,
    parse_articles,
    parse_events,
    parse_listing,
    unzip_single,
)
from cfds_intel.gdelt.store import (
    BatchRecord,
    FileState,
    file_states,
    first_batch,
    insert_ops_event,
    save_file,
    tables_size_bytes,
)

BATCH = timedelta(minutes=15)
#: Bytes por línea de `masterfilelist.txt` (con margen) para pedir solo su final.
_MASTER_LINE_BYTES = 140
_NO_STATE = FileState(ok=False, attempts=0)


@dataclass(frozen=True)
class FileResult:
    record: BatchRecord
    articles: list[GdeltArticle] = field(default_factory=list)
    events: list[GdeltEvent] = field(default_factory=list)


def floor_batch(ts: datetime) -> datetime:
    return ts.replace(minute=ts.minute - ts.minute % 15, second=0, microsecond=0)


def fetch_file(
    http: Http,
    cfg: GdeltConfig,
    batch_at: datetime,
    kind: str,
    listed: ListedFile | None,
    now: Callable[[], datetime],
) -> FileResult:
    """Baja y lee un archivo. Nunca guarda: devuelve el registro y las filas. `BlockedError`
    sube tal cual (el que llama registra y frena)."""
    name = file_name(batch_at, kind)
    url = cfg.base_url + name

    def record(status: str, **kw: object) -> BatchRecord:
        base: dict[str, object] = {
            "batch_at": batch_at,
            "file_kind": kind,
            "url": url,
            "expected_size": listed.size if listed else None,
            "expected_md5": listed.md5 if listed else None,
            "last_modified": None,
            "retrieved_at": now(),
            "available_at": None,
            "status": status,
            "http_status": None,
            "rows_read": 0,
            "rows_saved": 0,
            "detail": None,
        }
        base.update(kw)
        return BatchRecord(**base)  # type: ignore[arg-type]

    if listed is None:
        # No figura en la lista oficial: hueco, sin pedir nada.
        return FileResult(record("missing", detail="no figura en la lista de GDELT"))
    try:
        resp = http.get(name)
    except FetchFailedError as e:
        return FileResult(record("error", http_status=e.status, detail=e.detail[:300]))
    retrieved_at = now()
    lm = resp.last_modified
    if resp.status == 404:
        return FileResult(record("missing", http_status=404, retrieved_at=retrieved_at))
    if resp.status != 200:
        return FileResult(
            record(
                "error",
                http_status=resp.status,
                retrieved_at=retrieved_at,
                detail="HTTP inesperado",
            )
        )
    body = resp.body
    if len(body) != listed.size or hashlib.md5(body).hexdigest() != listed.md5:  # noqa: S324 (MD5 lo da GDELT, no es seguridad)
        return FileResult(
            record(
                "md5_mismatch",
                http_status=200,
                last_modified=lm,
                retrieved_at=retrieved_at,
                detail=f"{len(body)} B; se esperaban {listed.size} B con el MD5 de la lista",
            )
        )
    available_at = max(batch_at, lm) if lm is not None else max(batch_at, retrieved_at)
    times = Times(batch_at, available_at, retrieved_at)
    try:
        raw = unzip_single(body, cfg.max_unzipped_bytes)
        if kind == "export":
            read, events = parse_events(raw, times, cfg)
            articles: list[GdeltArticle] = []
        else:
            read, articles = parse_articles(raw, times, cfg)
            events = []
    except (BatchMismatchError, UnreadableFileError) as e:
        return FileResult(
            record(
                "invalid",
                http_status=200,
                last_modified=lm,
                retrieved_at=retrieved_at,
                detail=str(e)[:300],
            )
        )
    ok = record(
        "ok",
        http_status=200,
        last_modified=lm,
        retrieved_at=retrieved_at,
        available_at=available_at,
        rows_read=read,
        rows_saved=len(articles) + len(events),
    )
    return FileResult(ok, articles, events)


@dataclass
class RunReport:
    files: int = 0
    ok: int = 0
    gaps: int = 0
    articles: int = 0
    events: int = 0
    blocked: str | None = None
    note: str | None = None
    statuses: dict[str, int] = field(default_factory=dict)

    def add(self, rec: BatchRecord) -> None:
        self.files += 1
        self.statuses[rec.status] = self.statuses.get(rec.status, 0) + 1
        if rec.status == "ok":
            self.ok += 1
            if rec.file_kind == "gkg":
                self.articles += rec.rows_saved
            else:
                self.events += rec.rows_saved
        else:
            self.gaps += 1


def _process(
    conn: psycopg.Connection,
    http: Http,
    cfg: GdeltConfig,
    todo: list[tuple[datetime, str, ListedFile | None]],
    now: Callable[[], datetime],
    report: RunReport,
) -> None:
    for batch_at, kind, listed in todo:
        try:
            res = fetch_file(http, cfg, batch_at, kind, listed, now)
        except BlockedError as e:
            rec = BatchRecord(
                batch_at, kind, e.url, listed.size if listed else None,
                listed.md5 if listed else None, None, now(), None, "blocked", e.status, 0, 0,
                e.detail[:300],
            )  # fmt: skip
            save_file(conn, rec)
            report.add(rec)
            _block(conn, report, e, now())
            return
        report.add(save_file(conn, res.record, res.articles, res.events))


def _block(conn: psycopg.Connection, report: RunReport, e: BlockedError, ts: datetime) -> None:
    report.blocked = str(e)
    insert_ops_event(
        conn,
        ts,
        "error",
        "gdelt_blocked",
        {"message": "GDELT frenó la descarga; no se reintenta hasta el próximo ciclo",
         "url": e.url, "status": e.status, "detail": e.detail},
    )  # fmt: skip


def _listing(http: Http, name: str, byte_range: str | None = None) -> list[ListedFile]:
    resp = http.get(name, byte_range)
    if resp.status not in (200, 206):
        raise FetchFailedError(name, resp.status, f"HTTP {resp.status} al leer {name}")
    return parse_listing(resp.body.decode("utf-8", errors="replace"))


def _master_tail(http: Http, hours: float) -> dict[tuple[datetime, str], ListedFile]:
    """El final de `masterfilelist.txt` (pedido parcial con `Range`), no el archivo entero."""
    tail = int((hours * 4 + 8) * 3 * _MASTER_LINE_BYTES)
    return {(f.batch_at, f.kind): f for f in _listing(http, "masterfilelist.txt", f"bytes=-{tail}")}


def _check_size(conn: psycopg.Connection, cfg: GdeltConfig, ts: datetime) -> int:
    size = tables_size_bytes(conn)
    if size > cfg.max_total_bytes:
        insert_ops_event(
            conn,
            ts,
            "warn",
            "gdelt_size_cap",
            {
                "message": "Las tablas de GDELT pasaron [storage] max_total_gb; no se borró nada",
                "bytes": size,
                "cap_bytes": cfg.max_total_bytes,
            },
        )
    return size


def run_cycle(
    conn: psycopg.Connection, http: Http, cfg: GdeltConfig, now: Callable[[], datetime]
) -> RunReport:
    """Un ciclo (cron cada 15 min): el último lote y hasta `max_backlog_per_cycle` huecos."""
    report = RunReport()
    try:
        latest = _listing(http, "lastupdate.txt")
    except BlockedError as e:
        _block(conn, report, e, now())
        return report
    start = now()
    window_start = floor_batch(start - timedelta(hours=cfg.backlog_hours))
    states = file_states(conn, window_start)
    todo: list[tuple[datetime, str, ListedFile | None]] = [
        (f.batch_at, f.kind, f)
        for f in sorted(latest, key=lambda f: (f.batch_at, f.kind))
        if not states.get((f.batch_at, f.kind), _NO_STATE).ok
    ]
    newest = max((f.batch_at for f in latest), default=floor_batch(start))
    first = first_batch(conn)
    backlog: list[tuple[datetime, str]] = []
    if first is not None and cfg.max_backlog_per_cycle > 0:
        slot = max(window_start, first)
        taken = {(b, k) for b, k, _ in todo}
        while slot <= newest and len(backlog) < cfg.max_backlog_per_cycle:
            for kind in FILE_KINDS:
                st = states.get((slot, kind), _NO_STATE)
                if (
                    not st.ok
                    and st.attempts < cfg.max_attempts_per_file
                    and (slot, kind) not in taken
                    and len(backlog) < cfg.max_backlog_per_cycle
                ):
                    backlog.append((slot, kind))
            slot += BATCH
    try:
        if backlog:
            master = _master_tail(http, cfg.backlog_hours)
            todo += [(b, k, master.get((b, k))) for b, k in backlog]
    except BlockedError as e:
        _block(conn, report, e, now())
        return report
    except FetchFailedError as e:
        # Sin la lista no se sabe el MD5 de los huecos: quedan para el ciclo siguiente.
        report.note = f"huecos sin reintentar: {e}"
    _process(conn, http, cfg, todo, now, report)
    _check_size(conn, cfg, now())
    return report


def run_backfill(
    conn: psycopg.Connection,
    http: Http,
    cfg: GdeltConfig,
    now: Callable[[], datetime],
    days: int,
    progress: Callable[[RunReport], None] = lambda r: None,
) -> RunReport:
    """Carga los últimos `days` días, del lote más viejo al más nuevo. Salta lo ya guardado.
    Un lote que no figura en la lista oficial queda como hueco, sin pedirlo."""
    report = RunReport()
    try:
        master = _master_tail(http, days * 24)
    except BlockedError as e:
        _block(conn, report, e, now())
        return report
    if not master:
        raise FetchFailedError("masterfilelist.txt", None, "la lista vino vacía")
    newest = max(b for b, _ in master)
    first = floor_batch(now() - timedelta(days=days))
    states = file_states(conn, first)
    slot = first
    while slot <= newest:
        todo = [
            (slot, kind, master.get((slot, kind)))
            for kind in FILE_KINDS
            if not states.get((slot, kind), _NO_STATE).ok
        ]
        _process(conn, http, cfg, todo, now, report)
        if report.blocked:
            return report
        progress(report)
        slot += BATCH
    _check_size(conn, cfg, now())
    return report
