"""Posible almacenamiento flotante (#1048). Funciones puras.

Idea de `server/hubs.ts` de Tanker Tracker (MIT; ver THIRD_PARTY_NOTICES.md), con definición
medible en `[floating_storage]` de `config/tankers.toml`: cargado, quieto (sog ≤ max_knots y no
amarrado) durante al menos `min_days` seguidos, sin huecos de más de `max_gap_hours` entre
posiciones. Un hueco largo corta la racha: no se sabe qué hizo el buque mientras no se lo vio.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta

from cfds_intel.tankers.cargo import LoadState
from cfds_intel.tankers.config import FloatingStorageConfig


@dataclass(frozen=True)
class Fix:
    """Una posición del buque: hora, velocidad y estado de navegación."""

    at: datetime
    sog: float | None
    nav_status: int | None


def stationary_since(
    fixes: Sequence[Fix], cfg: FloatingStorageConfig, moored_status: int
) -> datetime | None:
    """Desde cuándo está quieto sin cortes, mirando hacia atrás desde la última posición. `None`
    si la última posición no es quieta (o no hay posiciones)."""
    ordered = sorted(fixes, key=lambda f: f.at, reverse=True)
    since: datetime | None = None
    newer: datetime | None = None
    for f in ordered:
        still = f.sog is not None and f.sog <= cfg.max_knots and f.nav_status != moored_status
        if not still:
            break
        if newer is not None and newer - f.at > timedelta(hours=cfg.max_gap_hours):
            break
        since = f.at
        newer = f.at
    return since


def is_floating_storage(
    state: LoadState, since: datetime | None, now: datetime, cfg: FloatingStorageConfig
) -> bool:
    return state == "laden" and since is not None and now - since >= timedelta(days=cfg.min_days)
