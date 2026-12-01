"""Buques tanque: carga estimada, posible almacenamiento flotante y sanciones (#1048).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.tankers snapshot
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.tankers sanctions
```
- `snapshot`: para el cron, cada `[snapshot] every_minutes`. Lee `ais_vessel_statics` y
  `ais_positions` (ADR 0022), estima la carga de cada buque tanque visto en las últimas
  `max_report_age_hours`, marca el posible almacenamiento flotante, cruza con la última lista de
  sanciones guardada y agrega una fila por buque a `tanker_estimates`. Después aplica la retención.
- `sanctions`: para el cron, una vez por día. Baja la lista SDN de OFAC y guarda sus buques en
  `sanctioned_vessels`. **Apagado** mientras `[sanctions] enabled = false` (ADR 0024 sin aprobar):
  dice que está apagado, no pide nada y sale con 0.

Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si algo falla, no guarda y sale con 1.
"""

import os
import sys
from collections.abc import Callable
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.tankers.config import SanctionsConfig, TankersConfig, load_config
from cfds_intel.tankers.sanctions import Matcher, SanctionsError, fetch_sdn, parse_sdn
from cfds_intel.tankers.snapshot import build_rows
from cfds_intel.tankers.store import (
    insert_estimates,
    insert_sanctions,
    latest_sanctions,
    load_vessels,
    purge_older_than,
)

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "tankers.toml"
USAGE = "uso: python -m cfds_intel.tankers {snapshot | sanctions}"

OFF = "tankers sanctions: apagado ([sanctions] enabled = false, ADR 0024 sin aprobar)"

Connect = Callable[[], psycopg.Connection]
Fetch = Callable[[SanctionsConfig], tuple[str, datetime]]


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def cmd_snapshot(cfg: TankersConfig, conn: psycopg.Connection, now: datetime) -> int:
    vessels = load_vessels(conn, now, cfg)
    listed, list_at = latest_sanctions(conn, now)
    matcher = Matcher.of(listed) if listed else None
    rows = build_rows(vessels, matcher, list_at, now, cfg)
    inserted = insert_estimates(conn, rows)
    purged = purge_older_than(conn, cfg.snapshot.retention_days, now)
    by_state: dict[str, int] = {}
    for r in rows:
        by_state[r.load_state] = by_state.get(r.load_state, 0) + 1
    floating = sum(r.floating_storage for r in rows)
    sanctioned = sum(r.sanction_name is not None for r in rows)
    print(
        f"tankers snapshot: {len(rows)} buques ({by_state}), {floating} posible almacenamiento "
        f"flotante, {sanctioned} en la lista de sanciones; {inserted} guardados, {purged} borrados"
    )
    return 0


def cmd_sanctions(cfg: TankersConfig, conn: psycopg.Connection, fetch: Fetch) -> int:
    if not cfg.sanctions.enabled:
        print(OFF)
        return 0
    text, published = fetch(cfg.sanctions)
    vessels = parse_sdn(text)
    inserted = insert_sanctions(conn, vessels, published, datetime.now(UTC))
    print(
        f"tankers sanctions: {len(vessels)} buques en la lista publicada {published:%Y-%m-%d %H:%M}"
        f" UTC; {inserted} filas nuevas"
    )
    return 0


def main(
    argv: list[str],
    env: dict[str, str] | None = None,
    connect: Connect = _connect,
    fetch: Fetch = fetch_sdn,
) -> int:
    env = dict(os.environ) if env is None else env
    args = argv[1:]
    if args not in (["snapshot"], ["sanctions"]):
        print(USAGE, file=sys.stderr)
        return 2
    if env.get("CFDS_DATA_MACHINE") != "1":
        print(
            "⚠️  tankers: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)", file=sys.stderr
        )
        return 2
    try:
        cfg = load_config(CONFIG.read_text())
        if args == ["sanctions"] and not cfg.sanctions.enabled:
            print(OFF)
            return 0
        with connect() as conn:
            if args == ["sanctions"]:
                return cmd_sanctions(cfg, conn, fetch)
            return cmd_snapshot(cfg, conn, datetime.now(UTC))
    except (SanctionsError, OSError, ValueError, psycopg.Error) as e:
        print(f"⚠️  tankers {args[0]}: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
