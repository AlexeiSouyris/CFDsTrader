"""Tránsitos de los pasos estrechos de energía desde IMF PortWatch (ADR 0022, #996).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.chokepoints portwatch
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.chokepoints portwatch --backfill
```
- `portwatch`: vuelve a leer los últimos `days_back` días (desde el 1 de enero de ese año) y
  guarda los días nuevos y las revisiones. Para el cron, una vez por día: PortWatch publica los
  martes a las 9 AM ET, con atraso, y a veces se demora.
- `--backfill`: lo mismo desde `backfill_from_year` (una vez).

Sin pedir nada con clave. Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si
PortWatch falla o responde algo raro, no guarda nada y sale con 1. Fuente: International
Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates.
"""

import os
import sys
from collections.abc import Callable
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg

from cfds_intel.chokepoints.config import ChokepointsConfig, load_config
from cfds_intel.chokepoints.portwatch import Opener, PortWatchError, fetch_days
from cfds_intel.chokepoints.store import insert_days, latest_figures, plan_rows
from cfds_intel.net import https_get

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "chokepoints.toml"
USAGE = "uso: python -m cfds_intel.chokepoints portwatch [--backfill]"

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


def main(
    argv: list[str],
    env: dict[str, str] | None = None,
    connect: Connect = _connect,
    opener: Opener = https_get,
) -> int:
    env = dict(os.environ) if env is None else env
    args = argv[1:]
    if not args or args[0] != "portwatch" or args[1:] not in ([], ["--backfill"]):
        print(USAGE, file=sys.stderr)
        return 2
    if env.get("CFDS_DATA_MACHINE") != "1":
        print(
            "⚠️  chokepoints: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)",
            file=sys.stderr,
        )
        return 2
    try:
        cfg = load_config(CONFIG.read_text())
        with connect() as conn:
            return cmd_portwatch(cfg, conn, opener, backfill=args[1:] == ["--backfill"])
    except (PortWatchError, OSError, ValueError) as e:
        print(f"⚠️  portwatch: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
