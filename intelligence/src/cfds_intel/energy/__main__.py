"""Ingesta semanal de la EIA (ADR 0021, #877).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.energy archive   # una vez
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.energy schedule  # semanal
CFDS_DATA_MACHINE=1 DATABASE_URL=... EIA_API_KEY=... uv run python -m cfds_intel.energy history
CFDS_DATA_MACHINE=1 DATABASE_URL=... EIA_API_KEY=... uv run python -m cfds_intel.energy live
```
- `archive`: carga las fechas de publicación del WPSR desde agosto de 2011
  (`config/eia/wpsr_archive_index.txt`). No pide nada a la red.
- `schedule`: lee las páginas de calendario del WPSR y del WNGSR (y la cabecera del informe del
  WNGSR, para las publicaciones fuera de calendario) y agrega las semanas que vienen.
- `history`: carga una vez todo el histórico de las 8 series (un pedido por serie). Todo es
  `revised` (la API da el valor vigente).
- `live`: para el cron cada `cron_period_minutes`. Lee la API solo si toca un intento (ADR 0021
  §4.1); si no, no hace nada.

Sin `EIA_API_KEY`, `history` y `live` fallan con un error claro. Ante 403 o 429 se frena todo sin
reintentar. Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Las fechas y horas se
muestran en UTC. Fuente: U.S. Energy Information Administration.
"""

import os
import sys
import time as time_mod
import urllib.request
from collections.abc import Callable
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.energy.api import (
    Client,
    EiaApiError,
    EiaRateLimitError,
    MissingKeyError,
    Opener,
    redact,
    require_key,
    source_url,
)
from cfds_intel.energy.archive import archive_releases
from cfds_intel.energy.config import EiaConfig, load_config
from cfds_intel.energy.live import due_reads
from cfds_intel.energy.schedule import (
    Release,
    ScheduleError,
    out_of_cycle_release,
    parse_release_header,
    parse_wngsr_schedule,
    parse_wpsr_schedule,
    plan_releases,
)
from cfds_intel.energy.store import (
    insert_releases,
    insert_values,
    latest_values,
    load_releases,
)
from cfds_intel.energy.values import LookAheadError, build_values
from cfds_intel.net import https_get
from cfds_intel.utc import utc_z

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "eia.toml"
ARCHIVE = ROOT / "config" / "eia" / "wpsr_archive_index.txt"
COMMANDS = ("archive", "schedule", "history", "live")
NEEDS_KEY = ("history", "live")

Connect = Callable[[], psycopg.Connection]


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def _page(cfg: EiaConfig, url: str, opener: Opener) -> str:
    req = urllib.request.Request(  # noqa: S310 (https, validado en load_config)
        url, headers={"User-Agent": cfg.user_agent, "Accept": "text/html"}
    )
    return opener(req, cfg.timeout_secs).decode("utf-8", errors="replace")


def cmd_schedule(cfg: EiaConfig, conn: psycopg.Connection, opener: Opener) -> int:
    known = load_releases(conn)
    now = datetime.now(UTC)
    wpsr = parse_wpsr_schedule(_page(cfg, cfg.reports["wpsr"].schedule_url, opener))
    time_mod.sleep(cfg.min_interval_secs)
    wngsr = parse_wngsr_schedule(
        _page(cfg, cfg.reports["wngsr"].schedule_url, opener), cfg.reports["wngsr"]
    )
    rows = plan_releases(cfg, "wpsr", wpsr, known, now) + plan_releases(
        cfg, "wngsr", wngsr, known, now
    )
    page_url = cfg.reports["wngsr"].release_page_url
    if page_url is not None:
        time_mod.sleep(cfg.min_interval_secs)
        header = parse_release_header(_page(cfg, page_url, opener))
        ooc = out_of_cycle_release(cfg, "wngsr", header, [*known, *rows], datetime.now(UTC))
        if ooc is not None:
            rows.append(ooc)
    rep = insert_releases(conn, rows)
    print(f"eia calendario: {rep.inserted} filas nuevas, {rep.unchanged} ya estaban")
    return 0


def cmd_archive(cfg: EiaConfig, conn: psycopg.Connection) -> int:
    rows = archive_releases(cfg, ARCHIVE.read_text())
    rep = insert_releases(conn, rows)
    print(
        f"eia índice del WPSR: {len(rows)} publicaciones ({rows[0].period_end} → "
        f"{rows[-1].period_end}) → {rep.inserted} nuevas, {rep.unchanged} ya estaban"
    )
    return 0


def ingest(
    cfg: EiaConfig, conn: psycopg.Connection, client: Client, reports: set[str], label: str
) -> int:
    """Lee las series de `reports` y guarda lo nuevo. Primero lee y valida todas: si una falla
    (por ejemplo, una semana antes de hora), no se guarda ninguna."""
    releases: list[Release] = load_releases(conn)
    batches = []
    for s in cfg.series:
        if s.report not in reports:
            continue
        points = client.fetch(s)
        now = datetime.now(UTC)
        rows = build_values(
            s,
            points,
            releases,
            latest_values(conn, s.id),
            now,
            source_url(cfg, s),
            history=label == "histórico",
        )
        batches.append((s, len(points), rows))
    with conn.transaction():
        for s, n, rows in batches:
            rep = insert_values(conn, rows)
            firsts = sum(1 for r in rows if r.vintage == "first")
            print(
                f"eia {label} {s.id}: {n} semanas → {rep.inserted} filas nuevas "
                f"({firsts} primer dato), {rep.unchanged} ya estaban"
            )
    return 0


def cmd_live(cfg: EiaConfig, conn: psycopg.Connection, client: Client) -> int:
    now = datetime.now(UTC)
    due = due_reads(cfg, load_releases(conn), now)
    if not due:
        return 0
    pending = []
    for d in due:
        week = d.release.period_end
        if all(week in latest_values(conn, s.id) for s in cfg.series_of(d.release.report)):
            continue
        pending.append(d)
    if not pending:
        return 0
    ingest(cfg, conn, client, {d.release.report for d in pending}, "en vivo")
    for d in pending:
        week = d.release.period_end
        missing = [
            s.id for s in cfg.series_of(d.release.report) if week not in latest_values(conn, s.id)
        ]
        if missing and d.last:
            print(
                f"⚠️  eia: {d.release.report} {week} (publicado {utc_z(d.release.scheduled_at)}) "
                f"todavía no está en la API para {missing} tras el último intento. "
                "Se vuelve a mirar en la próxima publicación.",
                file=sys.stderr,
            )
    return 0


def main(
    argv: list[str],
    env: dict[str, str] | None = None,
    connect: Connect = _connect,
    opener: Opener = https_get,
) -> int:
    env = dict(os.environ) if env is None else env
    if len(argv) != 2 or argv[1] not in COMMANDS:
        print(f"uso: python -m cfds_intel.energy {{{'|'.join(COMMANDS)}}}", file=sys.stderr)
        return 2
    cmd = argv[1]
    key = None
    try:
        if cmd in NEEDS_KEY:
            key = require_key(env)
        if env.get("CFDS_DATA_MACHINE") != "1":
            print(
                "⚠️  eia: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1, ADR 0021 §6.4)",
                file=sys.stderr,
            )
            return 2
        cfg = load_config(CONFIG.read_text())
        with connect() as conn:
            if cmd == "archive":
                return cmd_archive(cfg, conn)
            if cmd == "schedule":
                return cmd_schedule(cfg, conn, opener)
            if key is None:  # pragma: no cover (NEEDS_KEY la exige arriba)
                raise MissingKeyError("falta EIA_API_KEY")
            client = Client(cfg, key, opener)
            if cmd == "history":
                return ingest(cfg, conn, client, {"wpsr", "wngsr"}, "histórico")
            return cmd_live(cfg, conn, client)
    except MissingKeyError as e:
        print(f"⚠️  eia: {e}", file=sys.stderr)
        return 2
    except EiaRateLimitError as e:
        print(f"⚠️  eia: {redact(str(e), key)}", file=sys.stderr)
        return 1
    except (EiaApiError, LookAheadError, ScheduleError, OSError, ValueError) as e:
        print(f"⚠️  eia {cmd}: {redact(str(e), key)}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
