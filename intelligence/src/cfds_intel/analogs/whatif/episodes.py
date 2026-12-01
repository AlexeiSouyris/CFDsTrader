"""Episodios de un shock y reacciones de los objetivos (#1041). Funciones puras: sin base ni reloj.

```text
shock en i  = variación de la serie entre las observaciones i-1 e i (% o pb)
inicio      = cuando empieza el shock (cierre o publicación de i-1; en un gap, el cierre anterior)
conocido    = cuando el shock ya era público (cierre o publicación de i; en un gap, la apertura)
base        = último cierre del objetivo con fin <= inicio
reacción(h) = cierre de la vela k0 + h del objetivo / base - 1, con k0 = la primera que cierra
              con el shock conocido
```
- Solo velas cerradas y valores publicados; el plan del fuera de muestra lo decide quien llama
  (`oos_shock` y `oos_target`): un episodio o una reacción que lo toca no se usa.
- Episodios separados por `min_gap_sessions` observaciones de la serie del shock.
- Retornos en `Decimal` (CLAUDE.md §4). Percentiles por rango más cercano, los de los análogos v1
  (`analogs.search.nearest_rank`).
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import date, datetime, timedelta
from decimal import Decimal

from cfds_intel.analogs.search import nearest_rank
from cfds_intel.analogs.whatif.config import Kind, Shock

HUNDRED = Decimal(100)
# Un hueco mayor entre la base del objetivo y el inicio del shock es un dato que falta.
MAX_BASE_GAP = timedelta(days=5)


@dataclass(frozen=True)
class Obs:
    """Una observación de una serie del shock.

    `start`: cuando empieza su período (o la publicación anterior); `known`: cuando su valor ya
    era público; `open` solo en velas diarias (para el gap).
    """

    day: date
    start: datetime
    known: datetime
    open: Decimal | None
    close: Decimal


@dataclass(frozen=True)
class TBar:
    """Una vela diaria cerrada de un objetivo."""

    end: datetime
    close: Decimal


@dataclass(frozen=True)
class Episode:
    index: int
    day: date
    start: datetime
    known: datetime
    value: Decimal


def change(kind: Kind, prev: Obs, cur: Obs) -> Decimal | None:
    """Tamaño del shock entre dos observaciones: % (bp en tasas). `None` sin dato utilizable."""
    if kind == "rates":
        return (cur.close - prev.close) * HUNDRED
    if kind == "index_gap":
        if cur.open is None or prev.close <= 0:
            return None
        return (cur.open / prev.close - 1) * HUNDRED
    if prev.close <= 0 or cur.close <= 0:
        return None
    return (cur.close / prev.close - 1) * HUNDRED


def shock_window(kind: Kind, prev: Obs, cur: Obs) -> tuple[datetime, datetime]:
    """(inicio, conocido) del shock: en un gap se conoce en la apertura del día."""
    if kind == "index_gap":
        return prev.known, cur.start
    return prev.known, cur.known


def find_episodes(
    obs: Sequence[Obs], shock: Shock, min_gap: int, oos_shock: datetime
) -> list[Episode]:
    """Días con el shock, el primero de cada racha y separados por `min_gap` observaciones."""
    out: list[Episode] = []
    last = -(10**9)
    for i in range(1, len(obs)):
        start, known = shock_window(shock.kind, obs[i - 1], obs[i])
        if known > oos_shock:
            break
        v = change(shock.kind, obs[i - 1], obs[i])
        if v is None:
            continue
        hit = v >= shock.threshold if shock.direction == "up" else v <= -shock.threshold
        if hit and i - last > min_gap:
            out.append(Episode(i, obs[i].day, start, known, v))
            last = i
    return out


def reaction(
    bars: Sequence[TBar], ep: Episode, horizon: int, oos_target: datetime
) -> Decimal | None:
    """Reacción en % del objetivo al episodio en `horizon` sesiones, o `None` sin datos o si toca
    el fuera de muestra."""
    base = None
    for b in bars:
        if b.end <= ep.start:
            base = b
        else:
            break
    if base is None or ep.start - base.end > MAX_BASE_GAP or base.close <= 0:
        return None
    k0 = next((k for k, b in enumerate(bars) if b.end >= ep.known), None)
    if k0 is None or k0 + horizon >= len(bars):
        return None
    end = bars[k0 + horizon]
    if end.end > oos_target or end.close <= 0:
        return None
    return (end.close / base.close - 1) * HUNDRED


@dataclass(frozen=True)
class HorizonSummary:
    horizon: int
    n: int
    insufficient: bool
    percentiles: dict[int, Decimal]
    positive_pct: Decimal | None


def summarize(
    moves: Sequence[Decimal], horizon: int, percentiles: Sequence[int], min_episodes: int
) -> HorizonSummary:
    xs = sorted(moves)
    if not xs:
        return HorizonSummary(horizon, 0, True, {}, None)
    pos = Decimal(sum(1 for x in xs if x > 0)) / len(xs) * HUNDRED
    return HorizonSummary(
        horizon,
        len(xs),
        len(xs) < min_episodes,
        {p: nearest_rank(xs, p) for p in percentiles},
        pos,
    )
