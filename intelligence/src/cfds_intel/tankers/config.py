"""`config/tankers.toml` (#1048). Se valida al cargar: si algo no cumple, no corre nada."""

import tomllib
from dataclasses import dataclass

CATEGORIES = {"tanker_crude", "tanker_product", "tanker"}


class TankersConfigError(ValueError):
    """`config/tankers.toml` no cumple las reglas."""


@dataclass(frozen=True)
class SizeClass:
    name: str
    min_length_m: float
    min_beam_m: float
    laden_draught_m: float  # 0 = escala con la eslora
    block_coefficient: float
    lightship_fraction: float


@dataclass(frozen=True)
class InlandBarge:
    name: str
    min_length_m: float
    max_beam_m: float
    min_length_to_beam: float
    laden_draught_m: float
    ballast_draught_m: float
    block_coefficient: float
    lightship_fraction: float


@dataclass(frozen=True)
class EstimateConfig:
    seawater_density_t_m3: float
    cargo_share_of_deadweight: float
    barrels_per_tonne_low: float
    barrels_per_tonne_high: float
    laden_from: float
    partly_laden_from: float
    history_min_days: int
    stale_draught_days: int
    moored_status: int
    size_classes: tuple[SizeClass, ...]
    inland_barge: InlandBarge


@dataclass(frozen=True)
class SnapshotConfig:
    every_minutes: int
    categories: tuple[str, ...]
    max_report_age_hours: int
    lookback_days: int
    retention_days: int


@dataclass(frozen=True)
class FloatingStorageConfig:
    min_days: float
    max_knots: float
    max_gap_hours: float


@dataclass(frozen=True)
class SanctionsConfig:
    enabled: bool
    url: str
    user_agent: str
    timeout_secs: int
    refresh_hours: int


@dataclass(frozen=True)
class TankersConfig:
    snapshot: SnapshotConfig
    estimate: EstimateConfig
    floating_storage: FloatingStorageConfig
    sanctions: SanctionsConfig


def _num(v: object, name: str, lo: float, hi: float) -> float:
    if isinstance(v, bool) or not isinstance(v, int | float) or not lo <= v <= hi:
        raise TankersConfigError(f"{name} tiene que ser un número entre {lo} y {hi}")
    return float(v)


def _int(v: object, name: str, lo: int, hi: int) -> int:
    if isinstance(v, bool) or not isinstance(v, int) or not lo <= v <= hi:
        raise TankersConfigError(f"{name} tiene que ser un entero entre {lo} y {hi}")
    return v


def _str(v: object, name: str) -> str:
    if not isinstance(v, str) or not v.strip():
        raise TankersConfigError(f"{name} tiene que ser un texto no vacío")
    return v


def _table(raw: dict[str, object], name: str) -> dict[str, object]:
    t = raw.get(name)
    if not isinstance(t, dict):
        raise TankersConfigError(f"falta [{name}]")
    return t


def _size_class(c: object, i: int) -> SizeClass:
    if not isinstance(c, dict):
        raise TankersConfigError(f"size_class[{i}] no es una tabla")
    p = f"size_class[{i}]"
    return SizeClass(
        name=_str(c.get("name"), f"{p}.name"),
        min_length_m=_num(c.get("min_length_m"), f"{p}.min_length_m", 0, 500),
        min_beam_m=_num(c.get("min_beam_m"), f"{p}.min_beam_m", 0, 100),
        laden_draught_m=_num(c.get("laden_draught_m"), f"{p}.laden_draught_m", 0, 30),
        block_coefficient=_num(c.get("block_coefficient"), f"{p}.block_coefficient", 0.5, 0.95),
        lightship_fraction=_num(c.get("lightship_fraction"), f"{p}.lightship_fraction", 0.05, 0.5),
    )


def load_config(text: str) -> TankersConfig:
    raw = tomllib.loads(text)
    snap = _table(raw, "snapshot")
    cats = snap.get("categories")
    if not isinstance(cats, list) or not cats or not set(cats) <= CATEGORIES:
        raise TankersConfigError(
            f"snapshot.categories: lista no vacía dentro de {sorted(CATEGORIES)}"
        )
    snapshot = SnapshotConfig(
        every_minutes=_int(snap.get("every_minutes"), "snapshot.every_minutes", 5, 1440),
        categories=tuple(cats),
        max_report_age_hours=_int(
            snap.get("max_report_age_hours"), "snapshot.max_report_age_hours", 1, 72
        ),
        lookback_days=_int(snap.get("lookback_days"), "snapshot.lookback_days", 1, 90),
        retention_days=_int(snap.get("retention_days"), "snapshot.retention_days", 1, 365),
    )

    est = _table(raw, "estimate")
    classes = raw.get("size_class")
    if not isinstance(classes, list) or not classes:
        raise TankersConfigError("falta [[size_class]]")
    sizes = tuple(_size_class(c, i) for i, c in enumerate(classes))
    if sizes[-1].min_length_m != 0 or sizes[-1].min_beam_m != 0:
        raise TankersConfigError("la última size_class tiene que aceptar cualquier medida (0 y 0)")
    b = _table(raw, "inland_barge")
    barge = InlandBarge(
        name=_str(b.get("name"), "inland_barge.name"),
        min_length_m=_num(b.get("min_length_m"), "inland_barge.min_length_m", 10, 200),
        max_beam_m=_num(b.get("max_beam_m"), "inland_barge.max_beam_m", 5, 25),
        min_length_to_beam=_num(
            b.get("min_length_to_beam"), "inland_barge.min_length_to_beam", 4, 15
        ),
        laden_draught_m=_num(b.get("laden_draught_m"), "inland_barge.laden_draught_m", 1, 8),
        ballast_draught_m=_num(
            b.get("ballast_draught_m"), "inland_barge.ballast_draught_m", 0.3, 5
        ),
        block_coefficient=_num(
            b.get("block_coefficient"), "inland_barge.block_coefficient", 0.5, 0.95
        ),
        lightship_fraction=_num(
            b.get("lightship_fraction"), "inland_barge.lightship_fraction", 0.05, 0.5
        ),
    )
    if barge.ballast_draught_m >= barge.laden_draught_m:
        raise TankersConfigError(
            "inland_barge: el calado en lastre tiene que ser menor que el cargado"
        )
    low = _num(est.get("barrels_per_tonne_low"), "estimate.barrels_per_tonne_low", 5, 9)
    high = _num(est.get("barrels_per_tonne_high"), "estimate.barrels_per_tonne_high", 5, 9)
    laden = _num(est.get("laden_from"), "estimate.laden_from", 0.1, 1)
    partly = _num(est.get("partly_laden_from"), "estimate.partly_laden_from", 0.01, 1)
    if low > high or partly >= laden:
        raise TankersConfigError("estimate: barriles low ≤ high y partly_laden_from < laden_from")
    estimate = EstimateConfig(
        seawater_density_t_m3=_num(
            est.get("seawater_density_t_m3"), "estimate.seawater_density_t_m3", 1.0, 1.05
        ),
        cargo_share_of_deadweight=_num(
            est.get("cargo_share_of_deadweight"), "estimate.cargo_share_of_deadweight", 0.5, 1
        ),
        barrels_per_tonne_low=low,
        barrels_per_tonne_high=high,
        laden_from=laden,
        partly_laden_from=partly,
        history_min_days=_int(est.get("history_min_days"), "estimate.history_min_days", 1, 90),
        stale_draught_days=_int(
            est.get("stale_draught_days"), "estimate.stale_draught_days", 1, 365
        ),
        moored_status=_int(est.get("moored_status"), "estimate.moored_status", 0, 15),
        size_classes=sizes,
        inland_barge=barge,
    )

    fs = _table(raw, "floating_storage")
    floating = FloatingStorageConfig(
        min_days=_num(fs.get("min_days"), "floating_storage.min_days", 1, 60),
        max_knots=_num(fs.get("max_knots"), "floating_storage.max_knots", 0, 3),
        max_gap_hours=_num(fs.get("max_gap_hours"), "floating_storage.max_gap_hours", 1, 168),
    )
    if floating.min_days > snapshot.lookback_days:
        raise TankersConfigError("floating_storage.min_days no puede pasar snapshot.lookback_days")

    s = _table(raw, "sanctions")
    enabled = s.get("enabled")
    if not isinstance(enabled, bool):
        raise TankersConfigError("sanctions.enabled tiene que ser true o false")
    url = _str(s.get("url"), "sanctions.url")
    if not url.startswith("https://"):
        raise TankersConfigError("sanctions.url: solo https://")
    sanctions = SanctionsConfig(
        enabled=enabled,
        url=url,
        user_agent=_str(s.get("user_agent"), "sanctions.user_agent"),
        timeout_secs=_int(s.get("timeout_secs"), "sanctions.timeout_secs", 5, 600),
        refresh_hours=_int(s.get("refresh_hours"), "sanctions.refresh_hours", 1, 168),
    )
    return TankersConfig(snapshot, estimate, floating, sanctions)
