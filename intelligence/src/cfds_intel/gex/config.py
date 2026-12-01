"""`config/gex.toml` (ADR 0026, #1085). Se valida al cargar: si algo no cumple, no corre nada."""

import re
import tomllib
from dataclasses import dataclass
from datetime import time
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

NAME = re.compile(r"^[a-z][a-z0-9_]{0,31}$")
INSTRUMENT = re.compile(r"^[A-Z0-9][A-Z0-9._-]{0,31}$")
FIELD_KEYS = ("options_path", "spot_path", "symbol", "open_interest", "iv", "gamma", "iv_unit")


class GexError(ValueError):
    """Config, respuesta o datos que no cumplen las reglas: no se guarda nada."""


@dataclass(frozen=True)
class Fields:
    """Mapa de campos del JSON. Vacíos hasta verificar una respuesta real (ADR 0026)."""

    options_path: str
    spot_path: str
    symbol: str
    open_interest: str
    iv: str
    gamma: str
    iv_unit: str

    def missing(self) -> list[str]:
        need = ["options_path", "spot_path", "symbol", "open_interest", "iv", "iv_unit"]
        return [k for k in need if not getattr(self, k)]


MODES = ("file", "fetch")


@dataclass(frozen=True)
class SourceConfig:
    enabled: bool
    # "file": solo archivos guardados por el dueño (opción B del ADR 0026); "fetch": pedido a `url`
    mode: str
    inbox_dir: Path
    done_dir: Path
    rejected_dir: Path
    max_file_age_minutes: int
    url: str
    user_agent: str
    timeout_secs: int
    underlying: str
    name: str
    fields: Fields


@dataclass(frozen=True)
class ScheduleConfig:
    times_utc: tuple[time, ...]
    window_minutes: int
    latest_local: time
    timezone: ZoneInfo


@dataclass(frozen=True)
class SettlementConfig:
    am_roots: frozenset[str]
    am_time: time
    pm_time: time
    timezone: ZoneInfo


@dataclass(frozen=True)
class ModelConfig:
    risk_free_rate: Decimal
    dividend_yield: Decimal
    min_hours_to_expiry: int
    max_days_to_expiry: int
    strike_range_pct: Decimal
    multiplier: int


@dataclass(frozen=True)
class LevelsConfig:
    top_n: int
    flip_range_pct: Decimal
    flip_step_pct: Decimal


@dataclass(frozen=True)
class BasisTarget:
    label: str
    table: str
    instrument_id: str
    source: str | None


@dataclass(frozen=True)
class BasisConfig:
    spot_close_local: time
    max_lag_minutes: int
    targets: tuple[BasisTarget, ...]


@dataclass(frozen=True)
class GexConfig:
    source: SourceConfig
    schedule: ScheduleConfig
    settlement: SettlementConfig
    model: ModelConfig
    levels: LevelsConfig
    basis: BasisConfig


def _int(raw: dict[str, Any], key: str, lo: int, hi: int) -> int:
    v = raw.get(key)
    if not (isinstance(v, int) and not isinstance(v, bool) and lo <= v <= hi):
        raise GexError(f"{key} tiene que ser un entero entre {lo} y {hi}")
    return v


def _dec(raw: dict[str, Any], key: str, lo: Decimal, hi: Decimal) -> Decimal:
    v = raw.get(key)
    if not isinstance(v, str):
        raise GexError(f'{key} tiene que ser un decimal en texto ("0.04")')
    try:
        d = Decimal(v)
    except InvalidOperation as e:
        raise GexError(f"{key}: {v!r} no es un decimal") from e
    if not (d.is_finite() and lo <= d <= hi):
        raise GexError(f"{key} tiene que estar entre {lo} y {hi}")
    return d


def _str(raw: dict[str, Any], key: str) -> str:
    v = raw.get(key)
    if not (isinstance(v, str) and v.strip()):
        raise GexError(f"{key} tiene que ser un texto")
    return v


def _time(v: object, key: str) -> time:
    try:
        return time.fromisoformat(str(v))
    except ValueError as e:
        raise GexError(f"{key}: {v!r} no es una hora HH:MM") from e


def _tz(v: object, key: str) -> ZoneInfo:
    try:
        return ZoneInfo(str(v))
    except (ValueError, KeyError) as e:
        raise GexError(f"{key}: {v!r} no es una zona horaria") from e


def _dir(raw: dict[str, Any], key: str) -> Path:
    p = Path(_str(raw, key)).expanduser()
    if not p.is_absolute():
        raise GexError(f"source.{key} tiene que ser una ruta absoluta (o empezar con ~)")
    return p


def _fields(raw: dict[str, Any]) -> Fields:
    vals = {k: raw.get(k, "") for k in FIELD_KEYS}
    if set(raw) - set(FIELD_KEYS):
        raise GexError(
            f"source.fields con claves desconocidas: {sorted(set(raw) - set(FIELD_KEYS))}"
        )
    if not all(isinstance(v, str) for v in vals.values()):
        raise GexError("source.fields: todos los campos son textos")
    if vals["iv_unit"] not in ("", "fraction", "percent"):
        raise GexError("source.fields.iv_unit tiene que ser 'fraction' o 'percent'")
    return Fields(**vals)


def load_config(text: str) -> GexConfig:
    raw = tomllib.loads(text)
    src = raw.get("source", {})
    enabled = src.get("enabled")
    if not isinstance(enabled, bool):
        raise GexError("source.enabled tiene que ser true o false")
    mode = src.get("mode")
    if mode not in MODES:
        raise GexError(f"source.mode tiene que ser uno de {MODES}")
    inbox, done, rejected = (_dir(src, k) for k in ("inbox_dir", "done_dir", "rejected_dir"))
    if len({inbox, done, rejected}) != 3:
        raise GexError("source: inbox_dir, done_dir y rejected_dir tienen que ser distintas")
    url = _str(src, "url")
    if not url.startswith("https://cdn.cboe.com/"):
        raise GexError("source.url tiene que ser de https://cdn.cboe.com/ (ADR 0026)")
    name = _str(src, "name")
    if not NAME.match(name):
        raise GexError("source.name inválido")
    source = SourceConfig(
        enabled,
        mode,
        inbox,
        done,
        rejected,
        _int(src, "max_file_age_minutes", 1, 24 * 60),
        url,
        _str(src, "user_agent"),
        _int(src, "timeout_secs", 1, 600),
        _str(src, "underlying"),
        name,
        _fields(src.get("fields", {})),
    )

    sch = raw.get("schedule", {})
    times = sch.get("times_utc")
    if not (isinstance(times, list) and times):
        raise GexError("schedule.times_utc tiene que ser una lista de horas")
    schedule = ScheduleConfig(
        tuple(_time(t, "schedule.times_utc") for t in times),
        _int(sch, "window_minutes", 1, 120),
        _time(sch.get("latest_local"), "schedule.latest_local"),
        _tz(sch.get("timezone"), "schedule.timezone"),
    )

    st = raw.get("settlement", {})
    roots = st.get("am_roots")
    if not (isinstance(roots, list) and all(isinstance(r, str) for r in roots)):
        raise GexError("settlement.am_roots tiene que ser una lista de textos")
    settlement = SettlementConfig(
        frozenset(roots),
        _time(st.get("am_time"), "settlement.am_time"),
        _time(st.get("pm_time"), "settlement.pm_time"),
        _tz(st.get("timezone"), "settlement.timezone"),
    )

    m = raw.get("model", {})
    model = ModelConfig(
        _dec(m, "risk_free_rate", Decimal("-0.05"), Decimal("0.5")),
        _dec(m, "dividend_yield", Decimal(0), Decimal("0.2")),
        _int(m, "min_hours_to_expiry", 0, 48),
        _int(m, "max_days_to_expiry", 1, 1000),
        _dec(m, "strike_range_pct", Decimal(1), Decimal(100)),
        _int(m, "multiplier", 1, 10_000),
    )

    lv = raw.get("levels", {})
    levels = LevelsConfig(
        _int(lv, "top_n", 1, 50),
        _dec(lv, "flip_range_pct", Decimal(1), Decimal(50)),
        _dec(lv, "flip_step_pct", Decimal("0.01"), Decimal(5)),
    )

    b = raw.get("basis", {})
    targets = []
    for t in b.get("targets", []):
        table = _str(t, "table")
        if table not in ("candles", "futures_candles"):
            raise GexError("basis.targets.table tiene que ser 'candles' o 'futures_candles'")
        inst = _str(t, "instrument_id")
        if not INSTRUMENT.match(inst):
            raise GexError(f"basis.targets.instrument_id inválido: {inst!r}")
        source_name = t.get("source")
        if (table == "futures_candles") != isinstance(source_name, str):
            raise GexError("basis.targets.source va solo (y siempre) con futures_candles")
        targets.append(BasisTarget(_str(t, "label"), table, inst, source_name))
    if len({t.label for t in targets}) != len(targets):
        raise GexError("basis.targets: etiquetas repetidas")
    basis = BasisConfig(
        _time(b.get("spot_close_local"), "basis.spot_close_local"),
        _int(b, "max_lag_minutes", 1, 240),
        tuple(targets),
    )
    return GexConfig(source, schedule, settlement, model, levels, basis)
