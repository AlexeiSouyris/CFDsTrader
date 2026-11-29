"""`config/gdelt.toml`, validada al arrancar (CLAUDE.md §5b: nada hardcodeado)."""

import tomllib
from dataclasses import dataclass
from typing import Any

BASE_URL_PREFIX = "https://data.gdeltproject.org/gdeltv2/"


class GdeltConfigError(ValueError):
    """La configuración no cumple las reglas del ADR 0020."""


@dataclass(frozen=True)
class GdeltConfig:
    base_url: str
    user_agent: str
    timeout_secs: int
    min_interval_secs: float
    max_retries: int
    retry_backoff_secs: float
    max_unzipped_bytes: int
    max_backlog_per_cycle: int
    backlog_hours: int
    max_attempts_per_file: int
    backfill_days: int
    themes: frozenset[str]
    root_codes: frozenset[str]
    min_num_articles: int
    slack_minutes: int
    max_total_bytes: int


def _section(raw: dict[str, Any], name: str) -> dict[str, Any]:
    sec = raw.get(name)
    if not isinstance(sec, dict):
        raise GdeltConfigError(f"falta la sección [{name}]")
    return sec


def _int(sec: dict[str, Any], key: str, minimum: int) -> int:
    v = sec.get(key)
    if not (isinstance(v, int) and not isinstance(v, bool) and v >= minimum):
        raise GdeltConfigError(f"{key} tiene que ser un entero >= {minimum}")
    return v


def _num(sec: dict[str, Any], key: str, minimum: float) -> float:
    v = sec.get(key)
    if not (isinstance(v, int | float) and not isinstance(v, bool) and v >= minimum):
        raise GdeltConfigError(f"{key} tiene que ser un número >= {minimum}")
    return float(v)


def _codes(sec: dict[str, Any], key: str, pattern_ok: Any) -> frozenset[str]:
    v = sec.get(key)
    if not (isinstance(v, list) and v and all(isinstance(x, str) and pattern_ok(x) for x in v)):
        raise GdeltConfigError(f"{key} tiene que ser una lista no vacía de códigos válidos")
    return frozenset(v)


def load_config(text: str) -> GdeltConfig:
    raw = tomllib.loads(text)
    api = _section(raw, "api")
    url = api.get("base_url")
    if not (isinstance(url, str) and url.startswith(BASE_URL_PREFIX) and url.endswith("/")):
        raise GdeltConfigError(f"api.base_url tiene que ser {BASE_URL_PREFIX!r} (ADR 0020 §1)")
    ua = api.get("user_agent")
    if not (isinstance(ua, str) and ua.strip() and "@" not in ua):
        raise GdeltConfigError(
            "api.user_agent tiene que ser un texto genérico, sin datos personales"
        )
    if _section(raw, "streams").get("translation") is not False:
        raise GdeltConfigError("streams.translation: el flujo traducido está apagado en v1")
    cycle = _section(raw, "cycle")
    gkg = _section(raw, "gkg")
    events = _section(raw, "events")
    return GdeltConfig(
        base_url=url,
        user_agent=ua,
        timeout_secs=_int(api, "timeout_secs", 1),
        # Al menos 1 s entre pedidos (ADR 0020 §4.2).
        min_interval_secs=_num(api, "min_interval_secs", 1.0),
        max_retries=_int(api, "max_retries", 0),
        retry_backoff_secs=_num(api, "retry_backoff_secs", 1.0),
        max_unzipped_bytes=_int(api, "max_unzipped_mb", 1) * 1024 * 1024,
        max_backlog_per_cycle=_int(cycle, "max_backlog_per_cycle", 0),
        backlog_hours=_int(cycle, "backlog_hours", 1),
        max_attempts_per_file=_int(cycle, "max_attempts_per_file", 1),
        backfill_days=_int(_section(raw, "backfill"), "days", 1),
        themes=_codes(gkg, "themes", lambda x: x.replace("_", "").isalnum() and x.isupper()),
        root_codes=_codes(events, "root_codes", lambda x: x.isdigit() and len(x) == 2),
        min_num_articles=_int(events, "min_num_articles", 1),
        slack_minutes=_int(_section(raw, "backtest"), "slack_minutes", 0),
        max_total_bytes=_int(_section(raw, "storage"), "max_total_gb", 1) * 1024**3,
    )
