"""Foto diaria de GEX del SPX (ADR 0026, #1085).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gex snapshot
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gex snapshot --file cadena.json
```
- `snapshot`: para el cron, a las horas de `[schedule] times_utc`. Fuera de la ventana no hace
  nada. Pide la cadena una sola vez (o la lee de `--file`, opción B del ADR), calcula el GEX y la
  base, y guarda cadena y foto en una transacción. Después de `[schedule] latest_local` (Nueva
  York) se niega: el spot se toma como el cierre de contado anterior.
- **Apagado** mientras `[source] enabled = false` (ADR 0026 sin aprobar): dice que está apagado,
  no pide nada, no lee archivos y sale con 0.

Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si algo falla, no guarda y sale con 1.
"""

import os
import sys
from collections.abc import Callable, Mapping
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg

from cfds_intel.gex.basis import compute_basis, spot_at
from cfds_intel.gex.chain import fetch_chain, parse_chain
from cfds_intel.gex.config import GexConfig, GexError, ScheduleConfig, load_config
from cfds_intel.gex.levels import compute
from cfds_intel.gex.store import candle_close, insert_snapshot, snapshot_doc

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "gex.toml"
USAGE = "uso: python -m cfds_intel.gex snapshot [--file RUTA]"
OFF = "gex: apagado ([source] enabled = false, ADR 0026 sin aprobar): no se pide nada"

Connect = Callable[[], psycopg.Connection]


def due(now: datetime, sch: ScheduleConfig) -> bool:
    """¿`now` cae dentro de la ventana de alguna hora de `times_utc`?"""
    for t in sch.times_utc:
        start = datetime.combine(now.astimezone(UTC).date(), t, UTC)
        if start <= now < start + timedelta(minutes=sch.window_minutes):
            return True
    return False


def too_late(now: datetime, sch: ScheduleConfig) -> bool:
    local = now.astimezone(sch.timezone)
    return local.weekday() < 5 and local.time() > sch.latest_local


def run(cfg: GexConfig, text: str, conn: psycopg.Connection, now: datetime) -> str:
    chain = parse_chain(text, cfg.source.fields)
    at = spot_at(now, cfg.basis, cfg.schedule)
    result = compute(chain, now, cfg)
    bases = []
    for t in cfg.basis.targets:
        b = compute_basis(t.label, chain.spot, candle_close(conn, t, at, cfg.basis.max_lag_minutes))
        if b is not None:
            bases.append(b)
    doc = snapshot_doc(cfg, now, at, result, bases)
    n = insert_snapshot(conn, cfg, now, chain, doc)
    return (
        f"gex: {n} contratos guardados, {result.contracts_used} usados; régimen {result.regime}, "
        f"zero-gamma {result.zero_gamma}, call wall {result.call_wall}, "
        f"put wall {result.put_wall}; "
        f"base: {', '.join(f'{b.target} {b.basis}' for b in bases) or 'sin vela propia'}"
    )


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def main(
    args: list[str],
    env: Mapping[str, str],
    connect: Connect = _connect,
    now: datetime | None = None,
    fetch: Callable[[GexConfig], str] = lambda c: fetch_chain(c.source),
) -> int:
    file: Path | None = None
    if (
        args[:1] != ["snapshot"]
        or len(args) not in (1, 3)
        or (len(args) == 3 and args[1] != "--file")
    ):
        print(USAGE, file=sys.stderr)
        return 2
    if len(args) == 3:
        file = Path(args[2])
    if env.get("CFDS_DATA_MACHINE") != "1":
        print("⚠️  gex: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)", file=sys.stderr)
        return 2
    now = now or datetime.now(UTC)
    try:
        cfg = load_config(CONFIG.read_text())
        if not cfg.source.enabled:
            print(OFF)
            return 0
        if too_late(now, cfg.schedule):
            print("gex: ya pasó [schedule] latest_local: el spot no sería el cierre anterior")
            return 0
        if file is None and not due(now, cfg.schedule):
            print("gex: no es hora ([schedule] times_utc)")
            return 0
        text = file.read_text() if file is not None else fetch(cfg)
        with connect() as conn:
            print(run(cfg, text, conn, now))
    except (GexError, OSError, psycopg.Error) as e:
        print(f"gex: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
