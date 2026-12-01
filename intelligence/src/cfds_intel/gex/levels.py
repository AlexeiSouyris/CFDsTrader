"""GEX por strike, régimen, zero-gamma, call wall, put wall y niveles (ADR 0026, #1085).

Funciones puras: misma cadena y misma hora → mismo resultado.

```text
GEX de un contrato = OI * gamma * multiplicador * S² * 0,01   (dólares por 1 % del subyacente)
                     + en calls, - en puts
```
Supuesto (con incertidumbre, se muestra en la UI): los dealers están **comprados en calls y
vendidos en puts**. El interés abierto no dice quién está de cada lado; si el supuesto falla, el
signo está al revés.

La gamma (sensibilidad, no dinero) se calcula en `float` con Black-Scholes cuando la fuente no la
trae; los **dólares** se multiplican en `Decimal`.
"""

import math
from collections.abc import Iterable
from dataclasses import dataclass
from datetime import datetime, timedelta
from decimal import Decimal
from itertools import pairwise

from cfds_intel.gex.chain import Chain, Quote
from cfds_intel.gex.config import GexConfig, ModelConfig, SettlementConfig

ONE_PCT = Decimal("0.01")
YEAR_SECS = 365 * 24 * 3600


def expiry_at(q: Quote, st: SettlementConfig) -> datetime:
    at = st.am_time if q.root in st.am_roots else st.pm_time
    return datetime.combine(q.expiry, at, st.timezone)


def years_to_expiry(q: Quote, now: datetime, cfg: GexConfig) -> float | None:
    """`None` si el contrato ya venció o vence más allá de `max_days_to_expiry`."""
    left = expiry_at(q, cfg.settlement) - now
    if left <= timedelta(0) or left > timedelta(days=cfg.model.max_days_to_expiry):
        return None
    floor = timedelta(hours=cfg.model.min_hours_to_expiry)
    return max(left, floor).total_seconds() / YEAR_SECS


def bs_gamma(s: float, k: float, t: float, sigma: float, r: float, q: float) -> float:
    """Gamma de Black-Scholes (con dividendos continuos), por 1 punto del subyacente."""
    if s <= 0 or k <= 0 or t <= 0 or sigma <= 0:
        return 0.0
    vt = sigma * math.sqrt(t)
    d1 = (math.log(s / k) + (r - q + sigma * sigma / 2) * t) / vt
    return math.exp(-q * t) * math.exp(-d1 * d1 / 2) / (math.sqrt(2 * math.pi) * s * vt)


def _dec(x: float) -> Decimal:
    return Decimal(f"{x:.12g}")


@dataclass(frozen=True)
class Used:
    """Un contrato que entra en el cálculo, con su gamma y su tiempo."""

    quote: Quote
    t: float
    gamma: Decimal
    from_source: bool


@dataclass(frozen=True)
class StrikeGex:
    strike: Decimal
    call_gex: Decimal
    put_gex: Decimal

    @property
    def net_gex(self) -> Decimal:
        return self.call_gex + self.put_gex


@dataclass(frozen=True)
class GexResult:
    spot: Decimal
    contracts_used: int
    gamma_source: str  # "source", "black_scholes" o "mixed"
    total_gex: Decimal
    regime: str  # "positive", "negative" o "neutral"
    zero_gamma: Decimal | None
    call_wall: Decimal | None
    put_wall: Decimal | None
    strikes: tuple[StrikeGex, ...]
    top_levels: tuple[Decimal, ...]


def select(chain: Chain, now: datetime, cfg: GexConfig) -> list[Used]:
    """Contratos con OI > 0, sin vencer, en rango de strike y con gamma (fuente o BS)."""
    m: ModelConfig = cfg.model
    s = chain.spot
    lo = s * (1 - m.strike_range_pct / 100)
    hi = s * (1 + m.strike_range_pct / 100)
    r, q = float(m.risk_free_rate), float(m.dividend_yield)
    out: list[Used] = []
    for qt in chain.quotes:
        if qt.open_interest <= 0 or not (lo <= qt.strike <= hi):
            continue
        t = years_to_expiry(qt, now, cfg)
        if t is None:
            continue
        if qt.gamma is not None:
            out.append(Used(qt, t, qt.gamma, True))
        elif qt.iv is not None:
            g = bs_gamma(float(s), float(qt.strike), t, float(qt.iv), r, q)
            out.append(Used(qt, t, _dec(g), False))
    return out


def contract_gex(u: Used, spot: Decimal, multiplier: int) -> Decimal:
    v = u.quote.open_interest * u.gamma * multiplier * spot * spot * ONE_PCT
    return v if u.quote.option_type == "C" else -v


def _profile_total(used: Iterable[Used], s: float, cfg: GexConfig) -> Decimal:
    """GEX total si el spot fuera `s`, con la IV de cada contrato (solo contratos con IV)."""
    m = cfg.model
    r, q = float(m.risk_free_rate), float(m.dividend_yield)
    total = Decimal(0)
    spot = _dec(s)
    for u in used:
        if u.quote.iv is None:
            continue
        g = bs_gamma(s, float(u.quote.strike), u.t, float(u.quote.iv), r, q)
        v = u.quote.open_interest * _dec(g) * m.multiplier * spot * spot * ONE_PCT
        total += v if u.quote.option_type == "C" else -v
    return total


def zero_gamma(used: list[Used], spot: Decimal, cfg: GexConfig) -> Decimal | None:
    """Spot hipotético donde el GEX total cambia de signo, el más cercano al spot.

    Perfil en una grilla de ± `flip_range_pct` con paso `flip_step_pct`; interpolación lineal
    entre los dos puntos del cruce. `None` si no hay cruce en el rango.
    """
    lv = cfg.levels
    n = int(lv.flip_range_pct / lv.flip_step_pct)
    grid = [spot * (1 + lv.flip_step_pct * i / 100) for i in range(-n, n + 1)]
    vals = [_profile_total(used, float(x), cfg) for x in grid]
    best: Decimal | None = None
    for (x0, v0), (x1, v1) in pairwise(zip(grid, vals, strict=True)):
        if v0 == 0:
            cross = x0
        elif (v0 < 0) != (v1 < 0) and v1 != 0:
            cross = x0 + (x1 - x0) * (-v0) / (v1 - v0)
        else:
            continue
        if best is None or abs(cross - spot) < abs(best - spot):
            best = cross
    return None if best is None else best.quantize(Decimal("0.01"))


def compute(chain: Chain, now: datetime, cfg: GexConfig) -> GexResult:
    used = select(chain, now, cfg)
    spot = chain.spot
    by_strike: dict[Decimal, list[Decimal]] = {}
    for u in used:
        cell = by_strike.setdefault(u.quote.strike, [Decimal(0), Decimal(0)])
        cell[0 if u.quote.option_type == "C" else 1] += contract_gex(u, spot, cfg.model.multiplier)
    whole = Decimal(1)
    strikes = tuple(
        StrikeGex(k, c.quantize(whole), p.quantize(whole))
        for k, (c, p) in sorted(by_strike.items())
    )
    total = sum((s.net_gex for s in strikes), Decimal(0))
    regime = "positive" if total > 0 else "negative" if total < 0 else "neutral"
    calls = [s for s in strikes if s.call_gex > 0]
    puts = [s for s in strikes if s.put_gex < 0]
    call_wall = max(calls, key=lambda s: (s.call_gex, -s.strike)).strike if calls else None
    put_wall = min(puts, key=lambda s: (s.put_gex, s.strike)).strike if puts else None
    ranked = sorted(
        (s for s in strikes if s.net_gex != 0), key=lambda s: (-abs(s.net_gex), s.strike)
    )
    top = tuple(sorted(s.strike for s in ranked[: cfg.levels.top_n]))
    src = {u.from_source for u in used}
    gamma_source = "mixed" if len(src) == 2 else "source" if src == {True} else "black_scholes"
    return GexResult(
        spot=spot,
        contracts_used=len(used),
        gamma_source=gamma_source,
        total_gex=total,
        regime=regime,
        zero_gamma=zero_gamma(used, spot, cfg) if used else None,
        call_wall=call_wall,
        put_wall=put_wall,
        strikes=strikes,
        top_levels=top,
    )
