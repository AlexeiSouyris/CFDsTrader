"""¿Y si…? (#1041): episodios, reacciones sin mirar el futuro, fuera de muestra y contrato.
Series sintéticas."""

import json
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from decimal import Decimal
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.analogs.whatif.config import Shock, WhatIfConfigError, load_config
from cfds_intel.analogs.whatif.episodes import Obs, TBar, find_episodes, reaction, summarize
from cfds_intel.analogs.whatif.report import build_report

ROOT = Path(__file__).resolve().parents[2]
REAL = (ROOT / "config" / "whatif.toml").read_text()
SCHEMA = json.loads((ROOT / "contracts" / "whatif_report.v1.schema.json").read_text())
FAR = datetime(2030, 1, 1, tzinfo=UTC)


def daily(closes: list[str], opens: list[str] | None = None) -> list[Obs]:
    """Velas diarias de una serie: día i abre 13:00 y cierra 21:00 UTC."""
    out = []
    for i, c in enumerate(closes):
        d = date(2020, 1, 1) + timedelta(days=i)
        start = datetime(d.year, d.month, d.day, 13, tzinfo=UTC)
        o = Decimal(opens[i]) if opens else Decimal(c)
        out.append(Obs(d, start, start + timedelta(hours=8), o, Decimal(c)))
    return out


def target(closes: list[str]) -> list[TBar]:
    return [TBar(o.known, o.close) for o in daily(closes)]


OIL_UP = Shock("oil_up_5", "oil", "up", Decimal("5"), "x")


def test_real_config_is_valid() -> None:
    cfg = load_config(REAL)
    assert {s.kind for s in cfg.shocks} == {"oil", "rates", "vix", "index_gap"}
    assert {t.instrument_id for t in cfg.targets} >= {"US100", "DE40", "CL", "XAUUSD"}
    assert 0 in cfg.horizons


@pytest.mark.parametrize(
    "old,new",
    [
        ('threshold = "5"', 'threshold = "-5"'),
        ('kind = "oil"', 'kind = "gas"'),
        ("horizons = [0, 1, 5, 20]", "horizons = [5, 1]"),
        ('id = "oil_up_5"', 'id = "Oil Up"'),
        ('[shock_series.vix]\ntable = "vix_daily"', '[shock_series.vix]\ntable = "nada"'),
    ],
)
def test_invalid_config(old: str, new: str) -> None:
    assert old in REAL
    with pytest.raises(WhatIfConfigError):
        load_config(REAL.replace(old, new, 1))


def test_episodes_are_declustered_and_stop_at_out_of_sample() -> None:
    #         0      1      2      3      4      5      6      7
    obs = daily(["100", "106", "112", "113", "120", "121", "128", "130"])
    eps = find_episodes(obs, OIL_UP, min_gap=2, oos_shock=FAR)
    # +6 % en 1, +5,7 % en 2 (misma racha), +6,2 % en 4 (pasó el hueco), +5,8 % en 6.
    assert [e.index for e in eps] == [1, 4]
    assert [e.index for e in find_episodes(obs, OIL_UP, 0, FAR)] == [1, 2, 4, 6]
    # El fuera de muestra corta: el shock de 4 se conoce después.
    assert [e.index for e in find_episodes(obs, OIL_UP, 0, obs[3].known)] == [1, 2]
    down = Shock("d", "oil", "down", Decimal("5"), "x")
    assert find_episodes(obs, down, 0, FAR) == []


def test_gap_is_known_at_the_open_and_reaction_starts_before_the_shock() -> None:
    gap = Shock("g", "index_gap", "down", Decimal("2"), "x")
    obs = daily(["100", "97", "98"], opens=["100", "97.5", "98"])
    (ep,) = find_episodes(obs, gap, 0, FAR)
    assert ep.start == obs[0].known and ep.known == obs[1].start
    assert ep.value == Decimal("-2.5")
    bars = target(["200", "190", "195", "180"])
    # Base = cierre del día 0 (antes del shock); h0 = cierre del día 1 (ya con el gap conocido).
    assert reaction(bars, ep, 0, FAR) == Decimal("-5")
    assert reaction(bars, ep, 2, FAR) == Decimal("-10")
    # Sin velas suficientes o tocando el fuera de muestra: sin dato, nunca inventado.
    assert reaction(bars, ep, 3, FAR) is None
    assert reaction(bars, ep, 2, bars[2].end) is None


def test_reaction_never_uses_a_close_before_the_shock_is_known() -> None:
    obs = daily(["100", "110"])
    (ep,) = find_episodes(obs, OIL_UP, 0, FAR)
    bars = target(["50", "55", "60"])
    # El shock se conoce al cierre del día 1: h0 es ese cierre, nunca el del día 0.
    assert reaction(bars, ep, 0, FAR) == Decimal("10")
    # Base con un hueco largo antes del shock: dato que falta.
    far = [TBar(bars[0].end - timedelta(days=30), Decimal("50")), *bars[1:]]
    assert reaction(far, ep, 0, FAR) is None


def test_summary_percentiles_and_insufficient() -> None:
    moves = [Decimal(x) for x in ("-3", "-1", "0", "2", "5")]
    s = summarize(moves, 5, (10, 50, 90), 10)
    assert s.n == 5 and s.insufficient
    assert s.percentiles == {10: Decimal("-3"), 50: Decimal("0"), 90: Decimal("5")}
    assert s.positive_pct == Decimal("40")
    empty = summarize([], 1, (50,), 1)
    assert (empty.n, empty.percentiles, empty.positive_pct) == (0, {}, None)


def test_report_matches_contract() -> None:
    cfg = load_config(REAL)
    cfg = replace(cfg, min_episodes=1)
    oil = daily(["100", "106", "107", "100", "101", "102", "103", "104", "105", "106"] * 4)
    us = target([str(200 + i) for i in range(40)])
    obs = {cfg.shock_series["oil"].series_id: oil}
    bars = {t.series.series_id: us for t in cfg.targets}
    oos = {k: FAR for k in [*obs, *bars]}
    doc = build_report(cfg, obs, bars, oos, datetime(2026, 12, 1, tzinfo=UTC))
    errors = [e.message for e in Draft202012Validator(SCHEMA).iter_errors(doc)]
    assert errors == []
    oil_up = next(s for s in doc["shocks"] if s["id"] == "oil_up_5")
    assert oil_up["episodes"] and oil_up["targets"][0]["horizons"][0]["n"] > 0
    rates = next(s for s in doc["shocks"] if s["kind"] == "rates")
    assert rates["episodes"] == [] and rates["unit"] == "bp"
    assert all(h["n"] == 0 and h["positive_pct"] is None for h in rates["targets"][0]["horizons"])
