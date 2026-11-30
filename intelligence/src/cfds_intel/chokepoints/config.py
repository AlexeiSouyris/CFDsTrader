"""Configuración de los pasos estrechos (`config/chokepoints.toml`, ADR 0022). Se valida."""

import re
import tomllib
from dataclasses import dataclass

CHOKEPOINT_ID = re.compile(r"^chokepoint[0-9]{1,3}$")
FIPS = re.compile(r"^[A-Z]{2}$")


class ChokepointConfigError(ValueError):
    """`config/chokepoints.toml` no cumple las reglas: no se corre nada."""


@dataclass(frozen=True)
class Chokepoint:
    id: str
    portname: str
    name: str
    lon: float
    lat: float
    countries: tuple[str, ...]
    radius_km: float | None = None


@dataclass(frozen=True)
class PortWatchConfig:
    service_url: str
    citation: str
    user_agent: str
    timeout_secs: int
    page_size: int
    min_interval_secs: float
    days_back: int
    backfill_from_year: int


@dataclass(frozen=True)
class ConflictConfig:
    quad_classes: tuple[int, ...]
    window_days: int


@dataclass(frozen=True)
class AisConfig:
    url: str
    radius_km: float
    sample_minutes: int
    ship_type_min: int
    ship_type_max: int
    max_run_secs: int
    flush_secs: int
    retention_days: int
    purge_every_minutes: int
    max_table_mb: int
    reconnect_min_secs: int
    reconnect_max_secs: int

    def radius_of(self, c: "Chokepoint") -> float:
        return c.radius_km if c.radius_km is not None else self.radius_km


@dataclass(frozen=True)
class ChokepointsConfig:
    portwatch: PortWatchConfig
    conflict: ConflictConfig
    chokepoints: tuple[Chokepoint, ...]
    ais: AisConfig

    def by_id(self) -> dict[str, Chokepoint]:
        return {c.id: c for c in self.chokepoints}


def _int(v: object, name: str, lo: int, hi: int) -> int:
    if not (isinstance(v, int) and not isinstance(v, bool) and lo <= v <= hi):
        raise ChokepointConfigError(f"{name} tiene que ser un entero entre {lo} y {hi}")
    return v


def _num(v: object, name: str, lo: float, hi: float) -> float:
    if isinstance(v, bool) or not isinstance(v, int | float) or not lo <= float(v) <= hi:
        raise ChokepointConfigError(f"{name} tiene que ser un número entre {lo} y {hi}")
    return float(v)


def _str(v: object, name: str) -> str:
    if not isinstance(v, str) or not v.strip():
        raise ChokepointConfigError(f"{name} tiene que ser un texto no vacío")
    return v


def load_config(text: str) -> ChokepointsConfig:
    raw = tomllib.loads(text)
    pw = raw.get("portwatch")
    cf = raw.get("conflict")
    items = raw.get("chokepoint")
    if not isinstance(pw, dict) or not isinstance(cf, dict) or not isinstance(items, list):
        raise ChokepointConfigError("faltan [portwatch], [conflict] o [[chokepoint]]")
    url = _str(pw.get("service_url"), "portwatch.service_url")
    if not url.startswith("https://") or url.endswith("/"):
        raise ChokepointConfigError("portwatch.service_url: https:// y sin / al final")
    portwatch = PortWatchConfig(
        service_url=url,
        citation=_str(pw.get("citation"), "portwatch.citation"),
        user_agent=_str(pw.get("user_agent"), "portwatch.user_agent"),
        timeout_secs=_int(pw.get("timeout_secs"), "portwatch.timeout_secs", 1, 600),
        page_size=_int(pw.get("page_size"), "portwatch.page_size", 1, 10000),
        min_interval_secs=_num(pw.get("min_interval_secs"), "portwatch.min_interval_secs", 1, 60),
        days_back=_int(pw.get("days_back"), "portwatch.days_back", 7, 3650),
        backfill_from_year=_int(
            pw.get("backfill_from_year"), "portwatch.backfill_from_year", 2019, 2100
        ),
    )
    qc = cf.get("quad_classes")
    if (
        not isinstance(qc, list)
        or not qc
        or any(q not in (3, 4) or isinstance(q, bool) for q in qc)
    ):
        raise ChokepointConfigError("conflict.quad_classes: lista no vacía de 3 y/o 4")
    conflict = ConflictConfig(
        quad_classes=tuple(sorted(set(qc))),
        window_days=_int(cf.get("window_days"), "conflict.window_days", 1, 90),
    )
    out: list[Chokepoint] = []
    for i, c in enumerate(items):
        if not isinstance(c, dict):
            raise ChokepointConfigError(f"chokepoint[{i}] no es una tabla")
        cid = _str(c.get("id"), f"chokepoint[{i}].id")
        if not CHOKEPOINT_ID.match(cid):
            raise ChokepointConfigError(f"chokepoint[{i}].id inválido: {cid!r}")
        countries = c.get("countries")
        if (
            not isinstance(countries, list)
            or not countries
            or any(not isinstance(k, str) or not FIPS.match(k) for k in countries)
        ):
            raise ChokepointConfigError(f"{cid}.countries: lista no vacía de códigos FIPS")
        out.append(
            Chokepoint(
                id=cid,
                portname=_str(c.get("portname"), f"{cid}.portname"),
                name=_str(c.get("name"), f"{cid}.name"),
                lon=_num(c.get("lon"), f"{cid}.lon", -180, 180),
                lat=_num(c.get("lat"), f"{cid}.lat", -90, 90),
                countries=tuple(countries),
                radius_km=(
                    None
                    if c.get("radius_km") is None
                    else _num(c.get("radius_km"), f"{cid}.radius_km", 1, 500)
                ),
            )
        )
    if not out:
        raise ChokepointConfigError("no hay ningún [[chokepoint]]")
    ais = _ais(raw.get("ais"))
    if len({c.id for c in out}) != len(out):
        raise ChokepointConfigError("hay un id de paso repetido")
    return ChokepointsConfig(
        portwatch=portwatch, conflict=conflict, chokepoints=tuple(out), ais=ais
    )


def _ais(a: object) -> AisConfig:
    if not isinstance(a, dict):
        raise ChokepointConfigError("falta [ais]")
    url = _str(a.get("url"), "ais.url")
    if not url.startswith("wss://"):
        raise ChokepointConfigError("ais.url tiene que ser wss://")
    lo = _int(a.get("ship_type_min"), "ais.ship_type_min", 80, 89)
    hi = _int(a.get("ship_type_max"), "ais.ship_type_max", 80, 89)
    if lo > hi:
        raise ChokepointConfigError("ais.ship_type_min > ais.ship_type_max")
    rmin = _int(a.get("reconnect_min_secs"), "ais.reconnect_min_secs", 1, 3600)
    rmax = _int(a.get("reconnect_max_secs"), "ais.reconnect_max_secs", 1, 86400)
    if rmin > rmax:
        raise ChokepointConfigError("ais.reconnect_min_secs > ais.reconnect_max_secs")
    return AisConfig(
        url=url,
        radius_km=_num(a.get("radius_km"), "ais.radius_km", 1, 500),
        sample_minutes=_int(a.get("sample_minutes"), "ais.sample_minutes", 1, 1440),
        ship_type_min=lo,
        ship_type_max=hi,
        max_run_secs=_int(a.get("max_run_secs"), "ais.max_run_secs", 10, 3600),
        flush_secs=_int(a.get("flush_secs"), "ais.flush_secs", 1, 3600),
        retention_days=_int(a.get("retention_days"), "ais.retention_days", 1, 3650),
        purge_every_minutes=_int(a.get("purge_every_minutes"), "ais.purge_every_minutes", 1, 1440),
        max_table_mb=_int(a.get("max_table_mb"), "ais.max_table_mb", 10, 1_000_000),
        reconnect_min_secs=rmin,
        reconnect_max_secs=rmax,
    )
