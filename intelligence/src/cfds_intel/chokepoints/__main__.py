"""Tránsitos de los pasos estrechos de energía desde IMF PortWatch (ADR 0022, #996).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.chokepoints portwatch
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.chokepoints portwatch --backfill
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.chokepoints conflict
CFDS_DATA_MACHINE=1 AISSTREAM_API_KEY=... uv run python -m cfds_intel.chokepoints ais [--seconds N]
CFDS_DATA_MACHINE=1 AISSTREAM_API_KEY=... DATABASE_URL=... uv run python -m cfds_intel.chokepoints \
    ais --serve
```
- `portwatch`: vuelve a leer los últimos `days_back` días (desde el 1 de enero de ese año) y
  guarda los días nuevos y las revisiones. Para el cron, una vez por día: PortWatch publica los
  martes a las 9 AM ET, con atraso, y a veces se demora.
- `--backfill`: lo mismo desde `backfill_from_year` (una vez).
- `conflict`: cuenta los eventos de conflicto de GDELT (`gdelt_events`) de los últimos
  `window_days` en los países ribereños de cada paso y guarda una fila por paso. Para el cron,
  después de cada ciclo de GDELT.
- `ais` (fase 2, ADR 0022): escucha AISStream N segundos (60 por omisión, tope `max_run_secs`) en
  el radio de cada paso y muestra cuántos buques tanque distintos vio por paso, sin guardar nada.
  Sin `AISSTREAM_API_KEY` no se conecta: dice que está apagado y sale con 0.
- `ais --serve` (#1016): corre siempre (launchd `com.cfdstrader.ais`), se reconecta solo y guarda
  en `vessel_positions` con retención y tope de disco de `config/chokepoints.toml`.

Sin pedir nada con clave. Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si
PortWatch falla o responde algo raro, no guarda nada y sale con 1. Fuentes: International
Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates; The GDELT
Project.
"""

import asyncio
import os
import sys
from collections.abc import Callable
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg

from cfds_intel.chokepoints.ais import AisError, redact, run
from cfds_intel.chokepoints.ais import Connect as AisConnect
from cfds_intel.chokepoints.config import ChokepointsConfig, load_config
from cfds_intel.chokepoints.conflict import count_conflict, insert_counts
from cfds_intel.chokepoints.portwatch import Opener, PortWatchError, fetch_days
from cfds_intel.chokepoints.service import DbSink, serve
from cfds_intel.chokepoints.store import insert_days, latest_figures, plan_rows
from cfds_intel.net import https_get

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "chokepoints.toml"
USAGE = (
    "uso: python -m cfds_intel.chokepoints "
    "{portwatch [--backfill] | conflict | ais [--seconds N | --serve]}"
)

Connect = Callable[[], psycopg.Connection]


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def cmd_portwatch(
    cfg: ChokepointsConfig, conn: psycopg.Connection, opener: Opener, backfill: bool
) -> int:
    today = datetime.now(UTC).date()
    from_year = (
        cfg.portwatch.backfill_from_year
        if backfill
        else (today - timedelta(days=cfg.portwatch.days_back)).year
    )
    rows = fetch_days(cfg, from_year, opener)
    if not rows:
        print(f"portwatch: 0 filas desde {from_year}; no se guarda nada")
        return 0
    plan, rep = plan_rows(rows, latest_figures(conn, min(r.date for r in rows)))
    inserted = insert_days(conn, plan)
    last = max(r.date for r in rows)
    print(
        f"portwatch: {len(rows)} filas leídas (último día {last}) → {rep.new_days} días nuevos, "
        f"{rep.revisions} revisiones, {rep.unchanged} sin cambios; {inserted} guardadas"
    )
    return 0


def cmd_conflict(cfg: ChokepointsConfig, conn: psycopg.Connection, now: datetime) -> int:
    rows = count_conflict(conn, cfg, now)
    inserted = insert_counts(conn, rows)
    detail = ", ".join(f"{r.chokepoint_id}={r.n_events}" for r in rows)
    print(
        f"conflicto GDELT ({cfg.conflict.window_days} días hasta {now:%Y-%m-%dT%H:%MZ}): {detail}"
    )
    print(f"conflicto GDELT: {inserted} filas guardadas")
    return 0


def _ws_connect(url: str):  # type: ignore[no-untyped-def]  # pragma: no cover (red real)
    from websockets.asyncio.client import connect

    return connect(url, compression="deflate", open_timeout=30, ping_timeout=60, max_size=2**20)


def _seconds(args: list[str], cap: int) -> int | None:
    if args == ["ais"]:
        return min(60, cap)
    if len(args) == 3 and args[1] == "--seconds" and args[2].isdigit():
        n = int(args[2])
        return n if 1 <= n <= cap else None
    return None


def cmd_ais(cfg: ChokepointsConfig, key: str, seconds: int, connect: AisConnect) -> int:
    tracker = asyncio.run(run(cfg, key, seconds, connect, lambda: datetime.now(UTC)))
    names = {c.id: c.name for c in cfg.chokepoints} | {ln.id: ln.name for ln in cfg.ais.lanes}
    counts = ", ".join(f"{names[k]} {v}" for k, v in tracker.summary().items())
    print(
        f"ais (prueba de {seconds} s, no se guardó nada): {tracker.seen} mensajes, "
        f"{len(tracker.statics)} buques identificados; por paso y ruta: {counts}"
    )
    return 0


def main(
    argv: list[str],
    env: dict[str, str] | None = None,
    connect: Connect = _connect,
    opener: Opener = https_get,
    ws_connect: AisConnect = _ws_connect,
) -> int:
    env = dict(os.environ) if env is None else env
    args = argv[1:]
    ok = args in (["portwatch"], ["portwatch", "--backfill"], ["conflict"])
    if not ok and not (args and args[0] == "ais"):
        print(USAGE, file=sys.stderr)
        return 2
    if env.get("CFDS_DATA_MACHINE") != "1":
        print(
            "⚠️  chokepoints: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)",
            file=sys.stderr,
        )
        return 2
    if args[0] == "ais":
        return _main_ais(args, env, ws_connect)
    try:
        cfg = load_config(CONFIG.read_text())
        with connect() as conn:
            if args[0] == "conflict":
                return cmd_conflict(cfg, conn, datetime.now(UTC))
            return cmd_portwatch(cfg, conn, opener, backfill=args[1:] == ["--backfill"])
    except (PortWatchError, OSError, ValueError, psycopg.Error) as e:
        print(f"⚠️  chokepoints {args[0]}: {e}", file=sys.stderr)
        return 1


def _main_ais(
    args: list[str],
    env: dict[str, str],
    ws_connect: AisConnect,
    db_connect: Connect = lambda: psycopg.connect(os.environ["DATABASE_URL"], autocommit=True),
) -> int:
    key = env.get("AISSTREAM_API_KEY", "").strip() or None
    try:
        cfg = load_config(CONFIG.read_text())
        if args == ["ais", "--serve"]:
            if key is None:
                print("ais: apagado, falta AISSTREAM_API_KEY en el .env (ADR 0022, fase 2)")
                return 0
            sink = DbSink(cfg, db_connect, lambda m: print(m, flush=True))
            asyncio.run(
                serve(
                    cfg,
                    key,
                    ws_connect,
                    sink,
                    lambda: datetime.now(UTC),
                    log=lambda m: print(m, flush=True),
                )
            )
            return 0
        seconds = _seconds(args, cfg.ais.max_run_secs)
        if seconds is None:
            print(USAGE, file=sys.stderr)
            return 2
        if key is None:
            print("ais: apagado, falta AISSTREAM_API_KEY en el .env (ADR 0022, fase 2)")
            return 0
        return cmd_ais(cfg, key, seconds, ws_connect)
    except (AisError, OSError, ValueError) as e:
        print(f"⚠️  chokepoints ais: {redact(str(e), key)}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
