"""Una foto de los buques tanque: carga estimada, quietud, almacenamiento flotante y cruce con
sanciones (#1048). Función pura: misma entrada, misma salida. Solo usa datos con hora ≤ `now`."""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta
from itertools import pairwise

from cfds_intel.tankers.cargo import Basis, DraughtStats, LoadState, estimate_load
from cfds_intel.tankers.config import TankersConfig
from cfds_intel.tankers.sanctions import Matcher
from cfds_intel.tankers.storage import Fix, is_floating_storage, stationary_since


@dataclass(frozen=True)
class Position:
    at: datetime
    lat: float
    lon: float
    zone_id: str
    sog: float | None
    nav_status: int | None


@dataclass(frozen=True)
class VesselInput:
    mmsi: str
    imo: int | None
    name: str | None
    category: str
    length_m: float | None
    beam_m: float | None
    draught: float | None
    draughts: Sequence[tuple[datetime, float]]  # (hora, calado) de cada fila estática
    positions: Sequence[Position]


@dataclass(frozen=True)
class EstimateRow:
    """Una fila de `tanker_estimates` (contrato `tanker_estimate.v1`)."""

    mmsi: str
    computed_at: datetime
    imo: int | None
    name: str | None
    category: str
    lat: float
    lon: float
    zone_id: str
    position_at: datetime
    draught: float | None
    load_state: LoadState
    reason: str | None
    warning: str | None
    size_class: str | None
    deadweight_t: float | None
    load_fraction: float | None
    cargo_t: float | None
    barrels_low: float | None
    barrels_high: float | None
    basis: Basis | None
    stationary_since: datetime | None
    floating_storage: bool
    sanction_list_at: datetime | None
    sanction_name: str | None
    sanction_programs: str | None


def draught_stats(draughts: Sequence[tuple[datetime, float]]) -> DraughtStats | None:
    ordered = sorted(draughts)
    if not ordered:
        return None
    values = [d for _, d in ordered]
    last_change = ordered[0][0]
    for (_, prev), (at, cur) in pairwise(ordered):
        if cur != prev:
            last_change = at
    return DraughtStats(
        min=min(values),
        max=max(values),
        count=len(set(values)),
        first_at=ordered[0][0],
        last_change_at=last_change,
    )


def build_rows(
    vessels: Sequence[VesselInput],
    matcher: Matcher | None,
    list_at: datetime | None,
    now: datetime,
    cfg: TankersConfig,
) -> list[EstimateRow]:
    oldest = now - timedelta(hours=cfg.snapshot.max_report_age_hours)
    out: list[EstimateRow] = []
    for v in vessels:
        seen = [p for p in v.positions if p.at <= now]
        if not seen:
            continue
        last = max(seen, key=lambda p: p.at)
        if last.at <= oldest:
            continue
        draughts = [(at, d) for at, d in v.draughts if at <= now]
        est = estimate_load(
            v.length_m,
            v.beam_m,
            v.draught,
            last.nav_status,
            draught_stats(draughts),
            now,
            cfg.estimate,
        )
        since = stationary_since(
            [Fix(p.at, p.sog, p.nav_status) for p in seen],
            cfg.floating_storage,
            cfg.estimate.moored_status,
        )
        hit = matcher.lookup(v.imo, v.mmsi) if matcher is not None else None
        out.append(
            EstimateRow(
                mmsi=v.mmsi,
                computed_at=now,
                imo=v.imo,
                name=v.name,
                category=v.category,
                lat=last.lat,
                lon=last.lon,
                zone_id=last.zone_id,
                position_at=last.at,
                draught=v.draught,
                load_state=est.state,
                reason=est.reason,
                warning=est.warning,
                size_class=est.size_class,
                deadweight_t=est.deadweight_t,
                load_fraction=est.load_fraction,
                cargo_t=est.cargo_t,
                barrels_low=est.barrels_low,
                barrels_high=est.barrels_high,
                basis=est.basis,
                stationary_since=since,
                floating_storage=is_floating_storage(est.state, since, now, cfg.floating_storage),
                sanction_list_at=list_at if hit is not None else None,
                sanction_name=hit.name if hit is not None else None,
                sanction_programs=(", ".join(hit.programs)[:200] or None) if hit else None,
            )
        )
    return sorted(out, key=lambda r: r.mmsi)
