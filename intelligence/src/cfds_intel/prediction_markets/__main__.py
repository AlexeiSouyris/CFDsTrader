"""Fotos de mercados de predicción de Kalshi y Polymarket (ADR 0028, #1129).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.prediction_markets
```
Para el cron, una vez por hora: lee los mercados abiertos de las series de Kalshi y de las
etiquetas de Polymarket de `config/prediction_markets.toml` y guarda una foto por plataforma, con
la hora de lectura (§5b). Solo datos públicos, sin clave ni cuenta; nunca opera.

**Apagado** si `[kalshi] enabled` y `[polymarket] enabled` son `false` (ADR 0028 aprobado el
02-12-2026; las dos vienen prendidas): no abre ninguna conexión, dice «apagado» y sale con 0.
Sale con 1 si una plataforma encendida falló (la otra se guarda igual); los mercados mal formados
se saltan y se cuentan, hasta `common.max_bad_markets` por plataforma. Solo guarda en la
máquina de datos (`CFDS_DATA_MACHINE=1`). Informativo, no asesoramiento.
"""

import os
import sys
from collections.abc import Callable, Mapping
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.net import https_get
from cfds_intel.prediction_markets.config import PredictionMarketsError, load_config
from cfds_intel.prediction_markets.quotes import Opener, run

CONFIG = Path(__file__).resolve().parents[4] / "config" / "prediction_markets.toml"
OFF = "mercados de predicción: apagado en la config: no se pide nada"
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
    if args:
        print("uso: python -m cfds_intel.prediction_markets", file=sys.stderr)
        return 2
    try:
        cfg = load_config(config_text if config_text is not None else CONFIG.read_text())
    except PredictionMarketsError as e:
        print(f"mercados de predicción: config: {e}", file=sys.stderr)
        return 2
    if not (cfg.kalshi.enabled or cfg.polymarket.enabled):
        print(OFF)
        return 0
    if env.get("CFDS_DATA_MACHINE") != "1":
        print(
            "⚠️  mercados de predicción: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)",
            file=sys.stderr,
        )
        return 2
    try:
        with connect() as conn:
            r = run(cfg, opener, conn, now, lambda m: print(m, file=sys.stderr))
    except psycopg.Error as e:
        print(f"mercados de predicción: {e}", file=sys.stderr)
        return 1
    saved = ", ".join(f"{k} {v}" for k, v in r.saved.items()) or "nada"
    skipped = ", ".join(f"{k} {v}" for k, v in r.skipped.items()) or "ninguno"
    print(
        f"mercados de predicción: {r.requests} pedidos; guardados: {saved}; "
        f"salteados: {skipped}; borrados {r.purged}"
    )
    return 1 if r.failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
