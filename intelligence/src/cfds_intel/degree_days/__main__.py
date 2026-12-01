"""Grados-día diarios ponderados por población de NOAA CPC (ADR 0027, #1128).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.degree_days
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.degree_days --backfill
```
- Sin argumentos (cron, una vez por día después de `[schedule] run_after_utc`): normales y año en
  curso (y el anterior si `days_back` lo cruza); guarda los días nuevos o cambiados de los últimos
  `days_back` días. Cuatro pedidos.
- `--backfill`: lo mismo desde `[load] start_year` (una vez).
- **Apagado** con `[source] enabled = false` (hasta que el dueño apruebe el ADR 0027): no abre
  ninguna conexión, dice «apagado» y sale con 0.

Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si algo falla, no guarda nada y sale
con 1. Fuente: NOAA Climate Prediction Center (datos preliminares).
"""

import os
import sys
from collections.abc import Callable, Mapping
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.degree_days.cpc import DegreeDaysError, Opener, load_config, run
from cfds_intel.net import https_get

CONFIG = Path(__file__).resolve().parents[4] / "config" / "degree_days.toml"
USAGE = "uso: python -m cfds_intel.degree_days [--backfill]"
OFF = "grados-día: apagado ([source] enabled = false, ADR 0027 pendiente): no se pide nada"
Connect = Callable[[], psycopg.Connection]


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def main(
    args: list[str],
    env: Mapping[str, str],
    connect: Connect = _connect,
    opener: Opener = https_get,
    now: Callable[[], datetime] = lambda: datetime.now(UTC),
    config_text: str | None = None,
) -> int:
    if args not in ([], ["--backfill"]):
        print(USAGE, file=sys.stderr)
        return 2
    try:
        cfg = load_config(config_text if config_text is not None else CONFIG.read_text())
    except DegreeDaysError as e:
        print(f"grados-día: config: {e}", file=sys.stderr)
        return 2
    if not cfg.source.enabled:
        print(OFF)
        return 0
    if env.get("CFDS_DATA_MACHINE") != "1":
        print(
            "⚠️  grados-día: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)",
            file=sys.stderr,
        )
        return 2
    try:
        with connect() as conn:
            r = run(cfg, opener, conn, now, backfill=args == ["--backfill"])
    except (DegreeDaysError, OSError, UnicodeDecodeError, psycopg.Error) as e:
        print(f"grados-día: {type(e).__name__}: {e}", file=sys.stderr)
        return 1
    print(
        f"grados-día: {r.files} archivos, {r.rows} valores; {r.saved} guardados, {r.same} iguales"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
