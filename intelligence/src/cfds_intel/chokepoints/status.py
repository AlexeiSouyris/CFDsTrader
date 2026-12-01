"""Estado de cada paso estrecho según el AIS en vivo (#1032), contrato `chokepoint_ais_status.v1`.

Función pura. Para cada paso cuenta los buques distintos que se movían (sog ≥ `min_moving_knots`)
dentro de su radio en las últimas `window_hours` y lo compara con la misma ventana horaria de cada
uno de los `baseline_days` días anteriores. Una ventana (la de ahora o una de referencia) solo
vale si la fuente mandó datos en al menos `coverage_min` de sus horas: con la fuente caída, contar
cero no es «cerrado», es «sin datos».

Estados: `normal`, `reducido` (cociente < `reduced_below`), `casi_cerrado` (< `near_closed_below`)
y `sin_datos` (fuente caída, ventana actual sin cobertura, pocas ventanas de referencia o una
mediana menor que `min_baseline_vessels`). La incertidumbre va en `share_as_low`: la parte de las
ventanas de referencia con tan pocos buques o menos que ahora. Es contexto, no una señal.
"""

import statistics
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from datetime import datetime, timedelta

from cfds_intel.chokepoints.config import StatusConfig


@dataclass(frozen=True)
class Feed:
    last_message_at: datetime | None
    down_since: datetime | None


@dataclass(frozen=True)
class ChokepointStatus:
    chokepoint_id: str
    computed_at: datetime
    window_hours: int
    n_recent: int
    baseline_windows: int
    baseline_median: float | None
    baseline_min: int | None
    baseline_max: int | None
    share_as_low: float | None
    ratio: float | None
    coverage: float
    state: str
    reason: str | None
    feed_last_message_at: datetime | None
    feed_down_since: datetime | None
    source: str = "aisstream"


def coverage(covered_hours: set[int], day: int, window_hours: int) -> float:
    """Parte de las horas de la ventana `day` (0 = ahora) con algún dato de la fuente.
    Las horas se cuentan hacia atrás desde `now`: la hora `h` es (now - h - 1 h, now - h]."""
    start = day * 24
    hit = sum(1 for h in range(start, start + window_hours) if h in covered_hours)
    return hit / window_hours


def compute(
    cfg: StatusConfig,
    stale_minutes: int,
    chokepoint_id: str,
    now: datetime,
    hits: Mapping[int, Iterable[tuple[int, str]]],
    covered_hours: set[int],
    feed: Feed,
    source: str = "aisstream",
) -> ChokepointStatus:
    """`hits` es {día: [(hora hacia atrás, mmsi), ...]} solo
    de este paso, con buques en movimiento; `covered_hours` = horas hacia atrás con datos.
    Las dos cosas salen solo de `source` (ADR 0025): con una fuente nueva, las ventanas de
    referencia de la fuente vieja no tienen cobertura y la línea base se rehace sola."""
    w = cfg.window_hours

    def count(day: int) -> int:
        lo, hi = day * 24, day * 24 + w
        return len({m for h, m in hits.get(day, ()) if lo <= h < hi})

    cov = coverage(covered_hours, 0, w)
    n_recent = count(0)
    base = [
        count(d)
        for d in range(1, cfg.baseline_days + 1)
        if coverage(covered_hours, d, w) >= cfg.coverage_min
    ]
    med = float(statistics.median(base)) if base else None

    def out(state: str, reason: str | None) -> ChokepointStatus:
        ok = state != "sin_datos" or reason == "muestra chica"
        return ChokepointStatus(
            chokepoint_id=chokepoint_id,
            computed_at=now,
            window_hours=w,
            n_recent=n_recent,
            baseline_windows=len(base),
            baseline_median=med,
            baseline_min=min(base) if base else None,
            baseline_max=max(base) if base else None,
            share_as_low=(sum(1 for b in base if b <= n_recent) / len(base)) if base else None,
            ratio=(n_recent / med) if ok and med else None,
            coverage=round(cov, 4),
            state=state,
            reason=reason,
            feed_last_message_at=feed.last_message_at,
            feed_down_since=feed.down_since,
            source=source,
        )

    last = feed.last_message_at
    if last is None or now - last > timedelta(minutes=stale_minutes):
        return out("sin_datos", "fuente caída")
    if cov < cfg.coverage_min:
        return out("sin_datos", "ventana actual con huecos de la fuente")
    if len(base) < cfg.min_baseline_windows:
        return out("sin_datos", "línea base insuficiente")
    if med is None:  # no pasa: hay al menos min_baseline_windows ventanas
        return out("sin_datos", "línea base insuficiente")
    if med < cfg.min_baseline_vessels:
        return out("sin_datos", "muestra chica")
    ratio = n_recent / med
    if ratio < cfg.near_closed_below:
        return out("casi_cerrado", None)
    if ratio < cfg.reduced_below:
        return out("reducido", None)
    return out("normal", None)
