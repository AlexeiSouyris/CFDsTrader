"""Configuración de ¿Y si…? (`config/whatif.toml`), validada al cargar."""

import re
import tomllib
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from typing import Literal, cast

Kind = Literal["oil", "rates", "vix", "index_gap"]
Direction = Literal["up", "down"]
Table = Literal["futures_bars_1d", "treasury_yields", "vix_daily", "daily_candles"]

KINDS: tuple[Kind, ...] = ("oil", "rates", "vix", "index_gap")
TABLES: tuple[Table, ...] = ("futures_bars_1d", "treasury_yields", "vix_daily", "daily_candles")


class WhatIfConfigError(ValueError):
    """Configuración inválida: no se calcula nada."""


@dataclass(frozen=True)
class SeriesRef:
    table: Table
    id: str

    @property
    def series_id(self) -> str:
        return f"{self.table}:{self.id}"


@dataclass(frozen=True)
class Shock:
    id: str
    kind: Kind
    direction: Direction
    threshold: Decimal
    label: str

    @property
    def unit(self) -> Literal["pct", "bp"]:
        return "bp" if self.kind == "rates" else "pct"


@dataclass(frozen=True)
class Target:
    instrument_id: str
    series: SeriesRef


@dataclass(frozen=True)
class WhatIfConfig:
    version: int
    min_gap_sessions: int
    min_episodes: int
    horizons: tuple[int, ...]
    percentiles: tuple[int, ...]
    shock_series: dict[Kind, SeriesRef]
    shocks: tuple[Shock, ...]
    targets: tuple[Target, ...]

    @property
    def max_horizon(self) -> int:
        return max(self.horizons)


def _int(raw: object, key: str, minimum: int) -> int:
    v = raw.get(key) if isinstance(raw, dict) else None
    if not (isinstance(v, int) and not isinstance(v, bool) and v >= minimum):
        raise WhatIfConfigError(f"{key} tiene que ser un entero ≥ {minimum}")
    return v


def _ints(raw: object, key: str, lo: int, hi: int) -> tuple[int, ...]:
    v = raw.get(key) if isinstance(raw, dict) else None
    if not (
        isinstance(v, list)
        and v
        and all(isinstance(x, int) and not isinstance(x, bool) and lo <= x <= hi for x in v)
        and v == sorted(set(v))
    ):
        raise WhatIfConfigError(f"{key}: lista creciente de enteros entre {lo} y {hi}")
    return tuple(v)


def _series(raw: object, where: str) -> SeriesRef:
    if not isinstance(raw, dict):
        raise WhatIfConfigError(f"{where}: falta table e id")
    table, ident = raw.get("table"), raw.get("id")
    if table not in TABLES or not isinstance(ident, str) or not ident:
        raise WhatIfConfigError(f"{where}: table tiene que ser una de {TABLES} y id no vacío")
    return SeriesRef(cast(Table, table), ident)


def load_config(text: str) -> WhatIfConfig:
    raw = tomllib.loads(text)
    version = _int(raw, "version", 1)
    ep = raw.get("episodes", {})
    series_raw = raw.get("shock_series", {})
    if not isinstance(series_raw, dict) or set(series_raw) != set(KINDS):
        raise WhatIfConfigError(f"shock_series tiene que definir {KINDS}")
    shock_series = {cast(Kind, k): _series(v, f"shock_series.{k}") for k, v in series_raw.items()}
    shocks: list[Shock] = []
    for s in raw.get("shocks", []):
        sid, kind, direction, label = (s.get(k) for k in ("id", "kind", "direction", "label"))
        if not (isinstance(sid, str) and re.fullmatch(r"[a-z0-9_]{1,40}", sid)):
            raise WhatIfConfigError(f"shock con id inválido: {sid!r}")
        if kind not in KINDS or direction not in ("up", "down"):
            raise WhatIfConfigError(f"{sid}: kind o direction inválidos")
        if not isinstance(label, str) or not label.strip():
            raise WhatIfConfigError(f"{sid}: falta label")
        try:
            threshold = Decimal(str(s.get("threshold")))
        except InvalidOperation as e:
            raise WhatIfConfigError(f"{sid}: threshold no es un decimal") from e
        if not threshold > 0:
            raise WhatIfConfigError(
                f"{sid}: threshold tiene que ser > 0 (el signo va en direction)"
            )
        shocks.append(Shock(sid, cast(Kind, kind), cast(Direction, direction), threshold, label))
    if not shocks or len({s.id for s in shocks}) != len(shocks):
        raise WhatIfConfigError("hace falta al menos un shock y sin ids repetidos")
    targets = tuple(
        Target(t.get("instrument_id", ""), _series(t, f"targets.{t.get('instrument_id')}"))
        for t in raw.get("targets", [])
    )
    if (
        not targets
        or any(not t.instrument_id for t in targets)
        or len({t.instrument_id for t in targets}) != len(targets)
        or any(t.series.table not in ("daily_candles", "futures_bars_1d") for t in targets)
    ):
        raise WhatIfConfigError(
            "targets: ids únicos, con velas diarias (daily_candles o futures_bars_1d)"
        )
    return WhatIfConfig(
        version=version,
        min_gap_sessions=_int(ep, "min_gap_sessions", 0),
        min_episodes=_int(ep, "min_episodes", 1),
        horizons=_ints(ep, "horizons", 0, 260),
        percentiles=_ints(ep, "percentiles", 1, 99),
        shock_series=shock_series,
        shocks=tuple(shocks),
        targets=targets,
    )
