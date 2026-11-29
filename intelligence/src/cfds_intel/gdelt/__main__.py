"""Ingesta de GDELT 2.0 (ADR 0020, #876).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gdelt              # un ciclo
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gdelt --backfill   # 7 días
```
Un ciclo (cron a los :06, :21, :36 y :51) lee `lastupdate.txt`, baja el último lote (Events y
GKG) y reintenta hasta `[cycle] max_backlog_per_cycle` huecos. `--backfill [días]` carga los
últimos `[backfill] days` días (o los que se pidan), del más viejo al más nuevo, salteando lo ya
guardado. Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`, ADR 0020 §7.4).

Sale con 2 si GDELT frena la descarga (403, 429, desafío anti-bots: avisa en `ops_events` y no
reintenta) o si no es la máquina de datos; con 1 si falla la red al leer la lista.
"""

import argparse
import os
import sys
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.gdelt.config import load_config
from cfds_intel.gdelt.fetch import FetchFailedError, Http
from cfds_intel.gdelt.ingest import RunReport, run_backfill, run_cycle

CONFIG = Path(__file__).resolve().parents[4] / "config" / "gdelt.toml"


def _now() -> datetime:
    return datetime.now(UTC)


def _summary(r: RunReport, requests: int) -> str:
    st = ", ".join(f"{k} {v}" for k, v in sorted(r.statuses.items())) or "nada nuevo"
    return (
        f"GDELT: {r.files} archivos ({st}) → {r.articles} notas y {r.events} eventos nuevos; "
        f"{requests} pedidos"
    )


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="cfds_intel.gdelt")
    ap.add_argument("--backfill", nargs="?", type=int, const=0, metavar="DIAS")
    args = ap.parse_args(argv)
    if os.environ.get("CFDS_DATA_MACHINE") != "1":
        print("GDELT: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)", file=sys.stderr)
        return 2
    cfg = load_config(CONFIG.read_text())
    http = Http(cfg)
    with psycopg.connect(os.environ["DATABASE_URL"]) as conn:
        try:
            if args.backfill is not None:
                days = args.backfill or cfg.backfill_days

                def progress(r: RunReport) -> None:
                    if r.files and r.files % 40 == 0:
                        print(_summary(r, http.requests), flush=True)

                report = run_backfill(conn, http, cfg, _now, days, progress)
            else:
                report = run_cycle(conn, http, cfg, _now)
        except FetchFailedError as e:
            print(f"GDELT: {e}", file=sys.stderr)
            return 1
    print(f"{_now():%Y-%m-%dT%H:%M:%SZ} {_summary(report, http.requests)}")
    if report.note:
        print(f"GDELT: {report.note}", file=sys.stderr)
    if report.blocked:
        print(f"GDELT: frenado: {report.blocked}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
