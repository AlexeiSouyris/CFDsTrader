"""Carga estimada de un buque tanque por su calado y sus medidas (#1048). Función pura.

Adaptado de `server/cargo.ts` de Tanker Tracker (Copyright (c) 2026 lmillan1216, licencia MIT;
ver THIRD_PARTY_NOTICES.md). **No es una medición**: el calado lo escribe la tripulación.

    fracción de carga ≈ (calado - calado en lastre) / (calado cargado - calado en lastre)
    toneladas         ≈ fracción * porte bruto * parte del porte que es carga

El porte bruto sale de eslora, manga, calado cargado y el coeficiente de bloque de la clase.
Cuando el buque osciló entre cargado y vacío durante `history_min_days`, se usan sus propios
calados mínimo y máximo en vez de los de la clase.
"""

import math
from dataclasses import dataclass, replace
from datetime import datetime, timedelta
from typing import Literal

from cfds_intel.tankers.config import EstimateConfig, InlandBarge, SizeClass

LoadState = Literal["laden", "partly_laden", "ballast", "unknown"]
Basis = Literal["class", "history"]

MAX_DRAUGHT_M = 25.5


@dataclass(frozen=True)
class DraughtStats:
    """Calados distintos declarados por el buque en la ventana (solo se guardan los cambios)."""

    min: float
    max: float
    count: int
    first_at: datetime
    last_change_at: datetime


@dataclass(frozen=True)
class LoadEstimate:
    state: LoadState
    reason: str | None
    warning: str | None
    size_class: str | None
    deadweight_t: float | None
    load_fraction: float | None
    cargo_t: float | None
    barrels_low: float | None
    barrels_high: float | None
    laden_draught_m: float | None
    ballast_draught_m: float | None
    basis: Basis | None


UNKNOWN = LoadEstimate("unknown", None, None, None, None, None, None, None, None, None, None, None)


def size_class_for(
    length: float, beam: float | None, cfg: EstimateConfig
) -> SizeClass | InlandBarge:
    b = cfg.inland_barge
    if (
        beam is not None
        and beam <= b.max_beam_m
        and length >= b.min_length_m
        and length / beam >= b.min_length_to_beam
    ):
        return b
    for c in cfg.size_classes:
        if length >= c.min_length_m and (beam is None or beam >= c.min_beam_m):
            return c
    return cfg.size_classes[-1]


def round_significant(n: float, digits: int) -> float:
    if n == 0:
        return 0.0
    return round(n, digits - 1 - math.floor(math.log10(abs(n))))


def estimate_load(
    length: float | None,
    beam: float | None,
    draught: float | None,
    nav_status: int | None,
    stats: DraughtStats | None,
    now: datetime,
    cfg: EstimateConfig,
) -> LoadEstimate:
    if length is None:
        return replace(UNKNOWN, reason="el buque no declara sus medidas")
    sc = size_class_for(length, beam, cfg)
    lbp = length * 0.96
    width = beam if beam is not None else length / 5.6
    class_laden = sc.laden_draught_m if sc.laden_draught_m > 0 else max(3.0, 0.068 * lbp)
    # MARPOL: calado mínimo en lastre 2 m + 2 % de la eslora; suelen ir más hondos.
    class_ballast = (
        sc.ballast_draught_m
        if isinstance(sc, InlandBarge)
        else max(2 + 0.02 * lbp, 0.45 * class_laden)
    )

    def plausible(d: float) -> bool:
        return 0.3 * class_laden <= d <= min(MAX_DRAUGHT_M, 1.3 * class_laden)

    obs_min = stats.min if stats and plausible(stats.min) else None
    obs_max = stats.max if stats and plausible(stats.max) else None
    basis: Basis
    if (
        stats is not None
        and obs_min is not None
        and obs_max is not None
        and obs_max - obs_min >= 0.5 * (class_laden - class_ballast)
        and stats.last_change_at - stats.first_at >= timedelta(days=cfg.history_min_days)
    ):
        laden, ballast, basis = obs_max, obs_min, "history"
    else:
        laden = max(class_laden, obs_max or 0.0)
        ballast = min(class_ballast, obs_min if obs_min is not None else math.inf)
        basis = "class"

    deadweight = (
        sc.block_coefficient
        * lbp
        * width
        * laden
        * cfg.seawater_density_t_m3
        * (1 - sc.lightship_fraction)
    )
    sized = LoadEstimate(
        state="unknown",
        reason=None,
        warning=None,
        size_class=sc.name,
        deadweight_t=round_significant(deadweight, 3),
        load_fraction=None,
        cargo_t=None,
        barrels_low=None,
        barrels_high=None,
        laden_draught_m=round(laden, 1),
        ballast_draught_m=round(ballast, 1),
        basis=basis,
    )

    def unknown(reason: str) -> LoadEstimate:
        return replace(sized, reason=reason)

    if draught is None:
        return unknown("el buque no declara su calado")
    if not plausible(draught):
        return unknown("el calado declarado no encaja con el tamaño del buque")
    if nav_status == cfg.moored_status:
        return unknown("amarrado: puede estar cargando o descargando")
    if laden - ballast < 1:
        return unknown("rango de calado demasiado chico para estimar")

    fraction = min(1.0, max(0.0, (draught - ballast) / (laden - ballast)))
    cargo = fraction * deadweight * cfg.cargo_share_of_deadweight
    state: LoadState = (
        "laden"
        if fraction >= cfg.laden_from
        else "partly_laden"
        if fraction >= cfg.partly_laden_from
        else "ballast"
    )
    warning = None
    if stats is not None:
        unchanged = now - stats.last_change_at
        if unchanged > timedelta(days=cfg.stale_draught_days):
            warning = f"el calado no cambió en {unchanged.days} días: puede estar desactualizado"
    return replace(
        sized,
        state=state,
        warning=warning,
        load_fraction=round(fraction, 2),
        cargo_t=round_significant(cargo, 3),
        barrels_low=round_significant(cargo * cfg.barrels_per_tonne_low, 2),
        barrels_high=round_significant(cargo * cfg.barrels_per_tonne_high, 2),
    )
