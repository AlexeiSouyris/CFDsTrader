"""`config/prediction_markets.toml` (ADR 0028, #1129), validado al cargar."""

import re
import tomllib
from dataclasses import dataclass

TAG = re.compile(r"^[A-Za-z0-9_-]{1,60}$")


class PredictionMarketsError(ValueError):
    """Configuración o respuesta que no cumple las reglas: no se guarda nada de esa plataforma."""


@dataclass(frozen=True)
class Common:
    user_agent: str
    timeout_secs: int
    min_interval_secs: float
    retention_days: int
    # Mercados mal formados que se saltan por plataforma antes de dar la corrida por fallida.
    max_bad_markets: int


@dataclass(frozen=True)
class Venue:
    enabled: bool
    base_url: str
    tags: tuple[str, ...]
    page_limit: int
    max_pages: int


@dataclass(frozen=True)
class PredictionMarketsConfig:
    common: Common
    kalshi: Venue
    polymarket: Venue


def _int(v: object, what: str, lo: int, hi: int) -> int:
    if isinstance(v, bool) or not isinstance(v, int) or not lo <= v <= hi:
        raise PredictionMarketsError(f"{what} tiene que ser un entero entre {lo} y {hi}")
    return v


def _venue(raw: dict[str, object], name: str, prefix: str, tags_key: str, max_limit: int) -> Venue:
    enabled = raw.get("enabled")
    if not isinstance(enabled, bool):
        raise PredictionMarketsError(f"{name}.enabled tiene que ser true o false")
    url = raw.get("base_url")
    if not (isinstance(url, str) and url.startswith(prefix)):
        raise PredictionMarketsError(f"{name}.base_url tiene que empezar con {prefix}")
    tags = raw.get(tags_key)
    if (
        not isinstance(tags, list)
        or not tags
        or len(set(tags)) != len(tags)
        or not all(isinstance(t, str) and TAG.match(t) for t in tags)
    ):
        raise PredictionMarketsError(f"{name}.{tags_key}: lista sin repetidos de [A-Za-z0-9_-]")
    return Venue(
        enabled,
        url.rstrip("/"),
        tuple(tags),
        _int(raw.get("page_limit"), f"{name}.page_limit", 1, max_limit),
        _int(raw.get("max_pages"), f"{name}.max_pages", 1, 50),
    )


def load_config(text: str) -> PredictionMarketsConfig:
    raw = tomllib.loads(text)
    c = raw.get("common", {})
    ua = c.get("user_agent")
    if not (isinstance(ua, str) and ua.strip()):
        raise PredictionMarketsError("common.user_agent tiene que ser un texto")
    pause = c.get("min_interval_secs")
    if isinstance(pause, bool) or not isinstance(pause, int | float) or pause < 0:
        raise PredictionMarketsError("common.min_interval_secs tiene que ser ≥ 0")
    common = Common(
        ua,
        _int(c.get("timeout_secs"), "common.timeout_secs", 1, 300),
        float(pause),
        _int(c.get("retention_days"), "common.retention_days", 31, 3650),
        _int(c.get("max_bad_markets"), "common.max_bad_markets", 0, 1000),
    )
    return PredictionMarketsConfig(
        common,
        _venue(raw.get("kalshi", {}), "kalshi", "https://external-api.kalshi.com/", "series", 1000),
        _venue(
            raw.get("polymarket", {}),
            "polymarket",
            "https://gamma-api.polymarket.com",
            "tag_slugs",
            500,
        ),
    )
