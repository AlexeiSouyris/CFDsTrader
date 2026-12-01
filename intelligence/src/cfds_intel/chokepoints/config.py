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


GFW_VESSEL_TYPES = (
    "carrier",
    "seismic_vessel",
    "passenger",
    "other",
    "support",
    "bunker",
    "gear",
    "cargo",
    "fishing",
    "other_non_fishing",
    "insufficient_data",
)
"""Tipos que acepta el filtro de GFW (reference-data, «Vessel types supported», 01-12-2026)."""


@dataclass(frozen=True)
class GfwConfig:
    """Global Fishing Watch «AIS vessel presence» (ADR 0025 §1)."""

    report_url: str
    dataset: str
    vessel_types: tuple[str, ...]
    spatial_resolution: str
    days_back: int
    include_lanes: bool
    timeout_secs: int
    min_interval_secs: float
    user_agent: str
    citation: str
    citation_url: str
    retention_days: int


@dataclass(frozen=True)
class Lane:
    """Ruta clave: una caja [sur, oeste, norte, este] donde también se guardan buques (#1032)."""

    id: str
    name: str
    south: float
    west: float
    north: float
    east: float

    def contains(self, lat: float, lon: float) -> bool:
        return self.south <= lat <= self.north and self.west <= lon <= self.east


@dataclass(frozen=True)
class StatusConfig:
    every_minutes: int
    window_hours: int
    baseline_days: int
    min_baseline_windows: int
    min_baseline_vessels: float
    min_moving_knots: float
    coverage_min: float
    reduced_below: float
    near_closed_below: float


@dataclass(frozen=True)
class ClassifyConfig:
    crude_min_length_m: float
    product_max_length_m: float
    ulcv_min_length_m: float
    container_min_lb_ratio: float
    container_min_length_m: float
    bulk_max_lb_ratio: float
    bulk_min_length_m: float
    general_cargo_max_length_m: float
    lng_words: tuple[str, ...]
    lpg_words: tuple[str, ...]
    container_words: tuple[str, ...]
    bulk_words: tuple[str, ...]


SOURCES = ("aisstream", "datalastic", "myshiptracking", "none")
"""Fuentes de posiciones en vivo (ADR 0025): `[ais] source` elige una; `none` apaga el servicio."""
REST_SOURCES = ("datalastic", "myshiptracking")


@dataclass(frozen=True)
class RestSourceConfig:
    """Una fuente REST paga por buque devuelto (ADR 0025 §3). Apagada sin clave en el .env."""

    name: str
    base_url: str
    poll_minutes: int
    max_credits_per_day: int
    credits_per_vessel: int
    max_age_minutes: int
    timeout_secs: int
    include_lanes: bool
    extended: bool


@dataclass(frozen=True)
class AisConfig:
    source: str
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
    downsample_after_days: int
    downsample_minutes: int
    stale_minutes: int
    status: StatusConfig
    classify: ClassifyConfig
    lanes: tuple[Lane, ...]
    rest: dict[str, RestSourceConfig]
    credits_file: str

    def radius_of(self, c: "Chokepoint") -> float:
        return c.radius_km if c.radius_km is not None else self.radius_km

    def stale_minutes_of(self, source: str) -> int:
        """Sin datos en tantos minutos, la fuente se da por caída. Una fuente REST manda datos
        solo en cada consulta: se le dan dos vueltas de `poll_minutes`."""
        r = self.rest.get(source)
        return max(self.stale_minutes, 2 * r.poll_minutes) if r else self.stale_minutes


@dataclass(frozen=True)
class ChokepointsConfig:
    portwatch: PortWatchConfig
    conflict: ConflictConfig
    chokepoints: tuple[Chokepoint, ...]
    ais: AisConfig
    gfw: GfwConfig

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
        portwatch=portwatch,
        conflict=conflict,
        chokepoints=tuple(out),
        ais=ais,
        gfw=_gfw(raw.get("gfw")),
    )


def _gfw(g: object) -> GfwConfig:
    if not isinstance(g, dict):
        raise ChokepointConfigError("falta [gfw]")
    url = _str(g.get("report_url"), "gfw.report_url")
    if not url.startswith("https://") or url.endswith("/"):
        raise ChokepointConfigError("gfw.report_url: https:// y sin / al final")
    types = g.get("vessel_types")
    if (
        not isinstance(types, list)
        or not types
        or any(t not in GFW_VESSEL_TYPES for t in types)
        or len(set(types)) != len(types)
    ):
        raise ChokepointConfigError(
            f"gfw.vessel_types: lista sin repetidos de {', '.join(GFW_VESSEL_TYPES)}"
        )
    res = g.get("spatial_resolution")
    if res not in ("LOW", "HIGH"):
        raise ChokepointConfigError("gfw.spatial_resolution: LOW o HIGH")
    lanes = g.get("include_lanes")
    if not isinstance(lanes, bool):
        raise ChokepointConfigError("gfw.include_lanes: true o false")
    cite_url = _str(g.get("citation_url"), "gfw.citation_url")
    if not cite_url.startswith("https://"):
        raise ChokepointConfigError("gfw.citation_url: https://")
    return GfwConfig(
        report_url=url,
        dataset=_str(g.get("dataset"), "gfw.dataset"),
        vessel_types=tuple(sorted(types)),
        spatial_resolution=res,
        days_back=_int(g.get("days_back"), "gfw.days_back", 5, 90),
        include_lanes=lanes,
        timeout_secs=_int(g.get("timeout_secs"), "gfw.timeout_secs", 1, 600),
        min_interval_secs=_num(g.get("min_interval_secs"), "gfw.min_interval_secs", 0, 60),
        user_agent=_str(g.get("user_agent"), "gfw.user_agent"),
        citation=_str(g.get("citation"), "gfw.citation"),
        citation_url=cite_url,
        retention_days=_int(g.get("retention_days"), "gfw.retention_days", 31, 3650),
    )


def _ais(a: object) -> AisConfig:
    if not isinstance(a, dict):
        raise ChokepointConfigError("falta [ais]")
    url = _str(a.get("url"), "ais.url")
    if not url.startswith("wss://"):
        raise ChokepointConfigError("ais.url tiene que ser wss://")
    lo = _int(a.get("ship_type_min"), "ais.ship_type_min", 1, 99)
    hi = _int(a.get("ship_type_max"), "ais.ship_type_max", 1, 99)
    if lo > hi:
        raise ChokepointConfigError("ais.ship_type_min > ais.ship_type_max")
    rmin = _int(a.get("reconnect_min_secs"), "ais.reconnect_min_secs", 1, 3600)
    rmax = _int(a.get("reconnect_max_secs"), "ais.reconnect_max_secs", 1, 86400)
    if rmin > rmax:
        raise ChokepointConfigError("ais.reconnect_min_secs > ais.reconnect_max_secs")
    source = a.get("source")
    if source not in SOURCES:
        raise ChokepointConfigError(f"ais.source tiene que ser uno de {', '.join(SOURCES)}")
    stale = _int(a.get("stale_minutes"), "ais.stale_minutes", 1, 1440)
    rest = {n: _rest(a.get(n), n) for n in REST_SOURCES}
    return AisConfig(
        source=source,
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
        downsample_after_days=_int(
            a.get("downsample_after_days"), "ais.downsample_after_days", 1, 3650
        ),
        downsample_minutes=_int(a.get("downsample_minutes"), "ais.downsample_minutes", 1, 1440),
        stale_minutes=stale,
        status=_status(a.get("status")),
        classify=_classify(a.get("classify")),
        lanes=_lanes(a.get("lane")),
        rest=rest,
        credits_file=_str(a.get("credits_file"), "ais.credits_file"),
    )


def _rest(r: object, name: str) -> RestSourceConfig:
    if not isinstance(r, dict):
        raise ChokepointConfigError(f"falta [ais.{name}]")
    url = _str(r.get("base_url"), f"ais.{name}.base_url")
    if not url.startswith("https://") or not url.endswith("/"):
        raise ChokepointConfigError(f"ais.{name}.base_url: https:// y con / al final")
    lanes, extended = r.get("include_lanes"), r.get("extended")
    if not isinstance(lanes, bool) or not isinstance(extended, bool):
        raise ChokepointConfigError(f"ais.{name}: include_lanes y extended son true o false")
    return RestSourceConfig(
        name=name,
        base_url=url,
        poll_minutes=_int(r.get("poll_minutes"), f"ais.{name}.poll_minutes", 1, 1440),
        max_credits_per_day=_int(
            r.get("max_credits_per_day"), f"ais.{name}.max_credits_per_day", 0, 10_000_000
        ),
        credits_per_vessel=_int(
            r.get("credits_per_vessel"), f"ais.{name}.credits_per_vessel", 1, 10
        ),
        max_age_minutes=_int(r.get("max_age_minutes"), f"ais.{name}.max_age_minutes", 1, 1440),
        timeout_secs=_int(r.get("timeout_secs"), f"ais.{name}.timeout_secs", 1, 600),
        include_lanes=lanes,
        extended=extended,
    )


LANE_ID = re.compile(r"^[a-z][a-z0-9_]{0,39}$")


def _status(s: object) -> StatusConfig:
    if not isinstance(s, dict):
        raise ChokepointConfigError("falta [ais.status]")
    near = _num(s.get("near_closed_below"), "ais.status.near_closed_below", 0, 1)
    reduced = _num(s.get("reduced_below"), "ais.status.reduced_below", 0, 1)
    if near >= reduced:
        raise ChokepointConfigError("ais.status: near_closed_below < reduced_below")
    return StatusConfig(
        every_minutes=_int(s.get("every_minutes"), "ais.status.every_minutes", 1, 1440),
        window_hours=_int(s.get("window_hours"), "ais.status.window_hours", 1, 24),
        baseline_days=_int(s.get("baseline_days"), "ais.status.baseline_days", 1, 90),
        min_baseline_windows=_int(
            s.get("min_baseline_windows"), "ais.status.min_baseline_windows", 1, 90
        ),
        min_baseline_vessels=_num(
            s.get("min_baseline_vessels"), "ais.status.min_baseline_vessels", 0, 10000
        ),
        min_moving_knots=_num(s.get("min_moving_knots"), "ais.status.min_moving_knots", 0, 50),
        coverage_min=_num(s.get("coverage_min"), "ais.status.coverage_min", 0, 1),
        reduced_below=reduced,
        near_closed_below=near,
    )


def _words(v: object, name: str) -> tuple[str, ...]:
    if not isinstance(v, list) or any(not isinstance(w, str) or not w.strip() for w in v):
        raise ChokepointConfigError(f"{name}: lista de palabras")
    return tuple(w.strip().upper() for w in v)


def _classify(c: object) -> ClassifyConfig:
    if not isinstance(c, dict):
        raise ChokepointConfigError("falta [ais.classify]")

    def m(k: str) -> float:
        return _num(c.get(k), f"ais.classify.{k}", 1, 1022)

    def r(k: str) -> float:
        return _num(c.get(k), f"ais.classify.{k}", 1, 20)

    return ClassifyConfig(
        crude_min_length_m=m("crude_min_length_m"),
        product_max_length_m=m("product_max_length_m"),
        ulcv_min_length_m=m("ulcv_min_length_m"),
        container_min_lb_ratio=r("container_min_lb_ratio"),
        container_min_length_m=m("container_min_length_m"),
        bulk_max_lb_ratio=r("bulk_max_lb_ratio"),
        bulk_min_length_m=m("bulk_min_length_m"),
        general_cargo_max_length_m=m("general_cargo_max_length_m"),
        lng_words=_words(c.get("lng_words"), "ais.classify.lng_words"),
        lpg_words=_words(c.get("lpg_words"), "ais.classify.lpg_words"),
        container_words=_words(c.get("container_words"), "ais.classify.container_words"),
        bulk_words=_words(c.get("bulk_words"), "ais.classify.bulk_words"),
    )


def _lanes(items: object) -> tuple[Lane, ...]:
    if items is None:
        return ()
    if not isinstance(items, list):
        raise ChokepointConfigError("[[ais.lane]] tiene que ser una lista de tablas")
    out: list[Lane] = []
    for i, it in enumerate(items):
        if not isinstance(it, dict):
            raise ChokepointConfigError(f"ais.lane[{i}] no es una tabla")
        lid = _str(it.get("id"), f"ais.lane[{i}].id")
        if not LANE_ID.match(lid) or CHOKEPOINT_ID.match(lid):
            raise ChokepointConfigError(f"ais.lane[{i}].id inválido: {lid!r}")
        box = it.get("box")
        if not isinstance(box, list) or len(box) != 4:
            raise ChokepointConfigError(f"{lid}.box: [sur, oeste, norte, este]")
        s, w = _num(box[0], f"{lid}.sur", -90, 90), _num(box[1], f"{lid}.oeste", -180, 180)
        n, e = _num(box[2], f"{lid}.norte", -90, 90), _num(box[3], f"{lid}.este", -180, 180)
        if s >= n or w >= e:
            raise ChokepointConfigError(f"{lid}.box: sur < norte y oeste < este")
        out.append(Lane(lid, _str(it.get("name"), f"{lid}.name"), s, w, n, e))
    if len({x.id for x in out}) != len(out):
        raise ChokepointConfigError("hay un id de ruta repetido")
    return tuple(out)
