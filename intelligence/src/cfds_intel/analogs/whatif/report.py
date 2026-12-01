"""Arma el `whatif_report.v1` con los episodios y las reacciones (#1041). Puro: recibe las series
ya leídas y el inicio del fuera de muestra de cada una."""

from collections.abc import Mapping, Sequence
from datetime import datetime
from decimal import Decimal
from typing import Any

from cfds_intel.analogs.contract import aware_utc_z
from cfds_intel.analogs.whatif.config import WhatIfConfig
from cfds_intel.analogs.whatif.episodes import Obs, TBar, find_episodes, reaction, summarize

# Decimales de los números del informe.
PLACES = Decimal("0.0001")


def _dec(d: Decimal) -> str:
    """Decimal con hasta 4 decimales, sin exponente ni ceros de más."""
    text = format(d.quantize(PLACES).normalize(), "f")
    return "0" if text in ("-0", "0") else text


def build_report(
    cfg: WhatIfConfig,
    shock_obs: Mapping[str, Sequence[Obs]],
    target_bars: Mapping[str, Sequence[TBar]],
    oos: Mapping[str, datetime],
    computed_at: datetime,
) -> dict[str, Any]:
    """`shock_obs` y `target_bars` van por `series_id`; `oos` tiene el inicio del fuera de muestra
    de cada serie. Una serie sin datos da cero episodios o n = 0, nunca un número inventado."""
    shocks: list[dict[str, Any]] = []
    for shock in cfg.shocks:
        ref = cfg.shock_series[shock.kind]
        obs = shock_obs.get(ref.series_id, [])
        oos_shock = oos.get(ref.series_id)
        episodes = find_episodes(obs, shock, cfg.min_gap_sessions, oos_shock) if oos_shock else []
        targets: list[dict[str, Any]] = []
        for t in cfg.targets:
            bars = target_bars.get(t.series.series_id, [])
            oos_t = oos.get(t.series.series_id)
            horizons = []
            for h in cfg.horizons:
                moves = [
                    m
                    for ep in episodes
                    if oos_t is not None and (m := reaction(bars, ep, h, oos_t)) is not None
                ]
                s = summarize(moves, h, cfg.percentiles, cfg.min_episodes)
                horizons.append(
                    {
                        "horizon": h,
                        "n": s.n,
                        "insufficient": s.insufficient,
                        "percentiles": [
                            {"p": p, "move_pct": _dec(v)} for p, v in sorted(s.percentiles.items())
                        ],
                        "positive_pct": None if s.positive_pct is None else _dec(s.positive_pct),
                    }
                )
            targets.append(
                {
                    "instrument_id": t.instrument_id,
                    "series_id": t.series.series_id,
                    "horizons": horizons,
                }
            )
        shocks.append(
            {
                "id": shock.id,
                "kind": shock.kind,
                "direction": shock.direction,
                "threshold": _dec(shock.threshold),
                "unit": shock.unit,
                "label": shock.label,
                "series_id": ref.series_id,
                "episodes": [
                    {
                        "day": e.day.isoformat(),
                        "known_at": aware_utc_z(e.known),
                        "value": _dec(e.value),
                    }
                    for e in episodes
                ],
                "targets": targets,
            }
        )
    return {
        "config_version": cfg.version,
        "computed_at": aware_utc_z(computed_at),
        "horizons": list(cfg.horizons),
        "percentiles": list(cfg.percentiles),
        "min_episodes": cfg.min_episodes,
        "min_gap_sessions": cfg.min_gap_sessions,
        "out_of_sample": [
            {"series_id": k, "start": aware_utc_z(v)} for k, v in sorted(oos.items())
        ],
        "shocks": shocks,
    }
