"""Trades uno por uno (tick by tick) desde Databento, con tope duro acumulado (ADR 0023, #1082).

```text
uv run python -m cfds_intel.databento.ticks --estimate   # gratis: get_cost de cada esquema
uv run python -m cfds_intel.databento.ticks --run        # baja lo que falta, con el tope
```

Reglas:
- Config en `config/databento_ticks.toml` (`[ticks]`), validada al cargar.
- La key la lee el SDK oficial de `DATABENTO_API_KEY`: acá nunca se toca ni se imprime.
- Antes de cada pedido se pide `metadata.get_cost` (gratis) para **exactamente** ese pedido. Si
  lo ya gastado (registro local `ledger.jsonl`) más lo pedido en la corrida más este pedido pasa
  `max_usd`, se frena todo (código 2) sin bajar.
- Los archivos (`.dbn.zst`, el formato que entrega la API) van a `out_dir`, **fuera del repo**:
  el dato tiene licencia y nunca se commitea. Se escriben a un `.part` y se renombran al final.
- El registro de gastos es solo de agregar (append-only), con `retrieved_at` en UTC. Un pedido
  que ya está en el registro y cuyo archivo existe no se vuelve a bajar ni a pagar.
"""

import json
import os
import sys
import tomllib
from dataclasses import dataclass
from datetime import UTC, date, datetime
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Any, cast

from cfds_intel.databento.bars import BudgetError, Client, DatabentoError
from cfds_intel.utc import utc_z

CONFIG = Path(__file__).resolve().parents[4] / "config" / "databento_ticks.toml"
REPO = CONFIG.parents[1]
KEY_ENV = "DATABENTO_API_KEY"
SCHEMAS = ("trades", "tbbo")
LEDGER = "ledger.jsonl"
USAGE = "uso: python -m cfds_intel.databento.ticks (--estimate | --run)"
_KEYS = {
    "max_usd",
    "dataset",
    "symbol",
    "stype_in",
    "schemas",
    "start",
    "end",
    "oos_from",
    "out_dir",
}


class ConfigError(ValueError):
    """`config/databento_ticks.toml` no cumple las reglas."""


@dataclass(frozen=True)
class TicksConfig:
    max_usd: Decimal
    dataset: str
    symbol: str
    stype_in: str
    schemas: tuple[str, ...]
    start: date
    end: date
    oos_from: date
    out_dir: Path


def _date(v: object, name: str) -> date:
    if not isinstance(v, str):
        raise ConfigError(f"ticks.{name} tiene que ser AAAA-MM-DD")
    try:
        return date.fromisoformat(v)
    except ValueError as e:
        raise ConfigError(f"ticks.{name}: {v!r} no es AAAA-MM-DD") from e


def load_config(text: str, repo: Path = REPO) -> TicksConfig:
    raw = tomllib.loads(text)
    if set(raw) != {"ticks"}:
        raise ConfigError("tiene que haber solo la sección [ticks]")
    t = raw["ticks"]
    if set(t) != _KEYS:
        raise ConfigError(f"[ticks] tiene que tener exactamente {sorted(_KEYS)}")
    m = t["max_usd"]
    try:
        max_usd = Decimal(m) if isinstance(m, str) else Decimal("NaN")
    except InvalidOperation as e:
        raise ConfigError("ticks.max_usd tiene que ser un decimal como texto") from e
    if not max_usd.is_finite() or max_usd <= 0:
        raise ConfigError("ticks.max_usd tiene que ser un decimal como texto, mayor que 0")
    schemas = t["schemas"]
    if (
        not isinstance(schemas, list)
        or not schemas
        or any(s not in SCHEMAS for s in schemas)
        or len(set(schemas)) != len(schemas)
    ):
        raise ConfigError(f"ticks.schemas: lista sin repetidos de {list(SCHEMAS)}")
    if t["stype_in"] != "continuous":
        raise ConfigError("ticks.stype_in tiene que ser continuous")
    for k in ("dataset", "symbol", "out_dir"):
        if not isinstance(t[k], str) or not t[k]:
            raise ConfigError(f"ticks.{k} tiene que ser texto")
    start, end, oos = (
        _date(t["start"], "start"),
        _date(t["end"], "end"),
        _date(t["oos_from"], "oos_from"),
    )
    if start >= end:
        raise ConfigError("ticks.start tiene que ser anterior a ticks.end")
    if end > oos:
        raise ConfigError(f"ticks.end ({end}) cae en el tramo fuera de muestra ({oos})")
    out = Path(t["out_dir"]).expanduser().resolve()
    if out == repo.resolve() or repo.resolve() in out.parents:
        raise ConfigError("ticks.out_dir no puede estar dentro del repo (dato con licencia)")
    return TicksConfig(
        max_usd, t["dataset"], t["symbol"], "continuous", tuple(schemas), start, end, oos, out
    )


def request(cfg: TicksConfig, schema: str) -> dict[str, Any]:
    """El pedido exacto: el mismo para `get_cost` y para `get_range`."""
    return {
        "dataset": cfg.dataset,
        "symbols": [cfg.symbol],
        "schema": schema,
        "stype_in": cfg.stype_in,
        "start": cfg.start.isoformat(),
        "end": cfg.end.isoformat(),
    }


def file_name(cfg: TicksConfig, schema: str) -> str:
    return f"{cfg.dataset}_{cfg.symbol}_{schema}_{cfg.start}_{cfg.end}.dbn.zst"


def read_ledger(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def spent(entries: list[dict[str, Any]]) -> Decimal:
    return sum((Decimal(e["cost_usd"]) for e in entries), Decimal(0))


def check_cap(already: Decimal, cost: Decimal, max_usd: Decimal) -> Decimal:
    """Lo gastado más el pedido, o `BudgetError` si pasa el tope (sin bajar nada)."""
    total = already + cost
    if total > max_usd:
        raise BudgetError(
            f"lo gastado (USD {already:.2f}) más el pedido (USD {cost:.2f}) "
            f"pasa el tope de USD {max_usd}"
        )
    return total


def _done(cfg: TicksConfig, entries: list[dict[str, Any]], schema: str) -> bool:
    name = file_name(cfg, schema)
    return any(e["file"] == name for e in entries) and (cfg.out_dir / name).exists()


def estimate(c: Client, cfg: TicksConfig) -> dict[str, Decimal]:
    """`get_cost` (gratis) de cada esquema que falta bajar."""
    entries = read_ledger(cfg.out_dir / LEDGER)
    return {
        s: Decimal(str(c.metadata.get_cost(**request(cfg, s))))
        for s in cfg.schemas
        if not _done(cfg, entries, s)
    }


def run(c: Client, cfg: TicksConfig, now: datetime | None = None) -> list[dict[str, Any]]:
    """Baja cada esquema que falta, con el tope acumulado chequeado antes de cada pedido."""
    cfg.out_dir.mkdir(parents=True, exist_ok=True)
    ledger = cfg.out_dir / LEDGER
    added: list[dict[str, Any]] = []
    for schema in cfg.schemas:
        entries = read_ledger(ledger)
        if _done(cfg, entries, schema):
            print(f"{schema}: ya bajado, no se vuelve a pagar")
            continue
        req = request(cfg, schema)
        cost = Decimal(str(c.metadata.get_cost(**req)))
        total = check_cap(spent(entries), cost, cfg.max_usd)
        dest = cfg.out_dir / file_name(cfg, schema)
        part = dest.with_name(dest.name + ".part")
        try:
            c.timeseries.get_range(**req, path=str(part))
        except Exception as e:
            # P. ej. 402 `account_insufficient_funds` (crédito del portal agotado): no se cobra,
            # no queda archivo a medias y no se anota nada en el registro.
            part.unlink(missing_ok=True)
            first = str(e).splitlines()[0] if str(e) else ""
            raise DatabentoError(f"{schema}: Databento rechazó el pedido: {first}") from e
        part.replace(dest)
        entry = {
            "dataset": cfg.dataset,
            "symbol": cfg.symbol,
            "schema": schema,
            "start": req["start"],
            "end": req["end"],
            "cost_usd": str(cost),
            "file": dest.name,
            "bytes": dest.stat().st_size,
            "retrieved_at": utc_z(now or datetime.now(UTC)),
        }
        with ledger.open("a") as f:
            f.write(json.dumps(entry) + "\n")
        added.append(entry)
        print(
            f"{schema}: USD {cost:.4f}, {entry['bytes']} bytes; "
            f"acumulado USD {total:.4f} (tope USD {cfg.max_usd})"
        )
    return added


def client() -> Client:
    if not os.environ.get(KEY_ENV):
        raise DatabentoError(f"falta {KEY_ENV} en el entorno")
    import databento

    return cast(Client, databento.Historical())


def main(argv: list[str]) -> int:
    if len(argv) != 1 or argv[0] not in {"--estimate", "--run"}:
        print(USAGE, file=sys.stderr)
        return 1
    try:
        cfg = load_config(CONFIG.read_text())
        c = client()
        if argv[0] == "--estimate":
            entries = read_ledger(cfg.out_dir / LEDGER)
            costs = estimate(c, cfg)
            for s, v in costs.items():
                print(f"{s}: USD {v:.4f}")
            check_cap(spent(entries), sum(costs.values(), Decimal(0)), cfg.max_usd)
            print(f"gastado antes: USD {spent(entries):.4f} (tope USD {cfg.max_usd})")
        else:
            run(c, cfg)
    except BudgetError as e:
        print(f"frenado: {e}", file=sys.stderr)
        return 2
    except (ConfigError, DatabentoError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
