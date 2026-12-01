"""Fuentes AIS pagas por REST (ADR 0025 §3, #1105): Datalastic y MyShipTracking.

Las dos cobran por buque devuelto, así que cada consulta pasa por un tope de créditos por día
(`max_credits_per_day`, anotado en `credits_file` para que sobreviva a un reinicio). Antes de cada
pedido se estima su costo con lo que devolvió la misma zona la última vez; si no entra en lo que
queda del día, esa zona se salta hasta el día siguiente (UTC). Cada lector deja `Sighting`, la
forma común, y `poll_once` la pasa al `Tracker` (mismas zonas, submuestreo, clasificación y
guardado que AISStream). La clave va solo en un encabezado y nunca se imprime.

Formatos leídos el 01-12-2026, sin inventar campos:

- Datalastic «Location Traffic» (https://docs.datalastic.com): `GET vessel_inradius?lat&lon&radius`
  (millas náuticas, máx. 50), encabezado `x-api-key`. Respuesta `{"data": {"vessels": [...]}}` con
  `mmsi`, `imo`, `name`, `type` (texto: «Tanker», «Cargo - Hazard A (Major)», …), `lat`, `lon`,
  `speed`, `course`, `heading`, `navigation_status` (texto), `destination`, `last_position_UTC`,
  `eta_UTC`. No trae medidas ni calado. Solo radios: las rutas clave no se consultan.
- MyShipTracking «Vessels In Zone» (https://api.myshiptracking.com/docs/vessels-in-zone):
  `GET vessel/zone?minlat&maxlat&minlon&maxlon&minutesBack&response`, encabezado
  `Authorization: Bearer`. Respuesta `{"status": "success", "data": [...]}` con `mmsi`, `imo`,
  `vessel_name`, `vtype` (grupo: 7 carga, 8 tanque), `lat`, `lng`, `course`, `speed`,
  `nav_status`, `received`; con `response=extended` además `ais_type`, `size_a..d`, `draught`,
  `destination` y `eta` (3 créditos por buque).

El tipo AIS de Datalastic sale de su texto con la tabla estándar (carga 70, tanque 80, categoría
de peligro A a D = +1 a +4). El de MyShipTracking simple, del grupo (7 → 70, 8 → 80). Es una
aproximación anotada: solo importa para quedarse con carga y tanques.
"""

import json
import math
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

from cfds_intel.chokepoints.ais import Tracker, box_of
from cfds_intel.chokepoints.config import ChokepointsConfig, RestSourceConfig

Opener = Callable[[urllib.request.Request, int], bytes]
Log = Callable[[str], None]
KM_PER_NM = 1.852
DATALASTIC_MAX_NM = 50.0

NAV_STATUS = {
    "under way using engine": 0,
    "at anchor": 1,
    "not under command": 2,
    "restricted manoeuverability": 3,
    "restricted maneuverability": 3,
    "constrained by her draught": 4,
    "moored": 5,
    "aground": 6,
    "engaged in fishing": 7,
    "under way sailing": 8,
}


class RestError(RuntimeError):
    """La fuente respondió un error o algo que no es la forma documentada."""


@dataclass(frozen=True)
class Sighting:
    """Un buque visto por una fuente REST, ya normalizado."""

    mmsi: str
    ship_type: int
    imo: int | None
    name: str | None
    length: float | None
    beam: float | None
    draught: float | None
    destination: str | None
    eta: datetime | None
    lat: float | None
    lon: float | None
    sog: float | None
    cog: float | None
    heading: int | None
    nav_status: int | None


@dataclass(frozen=True)
class Zone:
    """Una consulta: el id de la zona y el pedido sin la clave."""

    zone_id: str
    url: str


def _num(v: object) -> float | None:
    if isinstance(v, bool):
        return None
    if isinstance(v, int | float):
        return float(v) if math.isfinite(v) else None
    if isinstance(v, str):
        try:
            f = float(v)
        except ValueError:
            return None
        return f if math.isfinite(f) else None
    return None


def _int(v: object) -> int | None:
    f = _num(v)
    return int(f) if f is not None and f == int(f) else None


def _text(v: object) -> str | None:
    if not isinstance(v, str):
        return None
    return v.strip()[:40] or None


def _mmsi(v: object) -> str | None:
    m = _int(v)
    return f"{m:09d}" if m is not None and 0 < m < 1_000_000_000 else None


def _utc(v: object) -> datetime | None:
    if not isinstance(v, str) or not v.strip():
        return None
    try:
        t = datetime.fromisoformat(v.strip().replace("Z", "+00:00"))
    except ValueError:
        return None
    return t.replace(tzinfo=UTC) if t.tzinfo is None else t.astimezone(UTC)


def _dim(v: object) -> int:
    n = _int(v)
    return n if n is not None and n > 0 else 0


def datalastic_ship_type(text: object) -> int | None:
    """«Tanker» → 80, «Cargo - Hazard A (Major)» → 71, «Tanker: Hazardous category D» → 84."""
    if not isinstance(text, str):
        return None
    t = text.strip().lower()
    base = 70 if t.startswith("cargo") else 80 if t.startswith("tanker") else None
    if base is None:
        return None
    for i, letter in enumerate("abcd", start=1):
        if f"hazard {letter}" in t or f"category {letter}" in t:
            return base + i
    return base


def nav_status_of(v: object) -> int | None:
    n = _int(v)
    if n is not None:
        return n if 0 <= n <= 15 else None
    return NAV_STATUS.get(v.strip().lower()) if isinstance(v, str) else None


def datalastic_zones(cfg: ChokepointsConfig, rc: RestSourceConfig) -> list[Zone]:
    """Un círculo por paso, con el radio de la config pasado a millas (tope 50)."""
    out = []
    for c in cfg.chokepoints:
        nm = min(cfg.ais.radius_of(c) / KM_PER_NM, DATALASTIC_MAX_NM)
        q = urllib.parse.urlencode({"lat": c.lat, "lon": c.lon, "radius": round(nm, 1)})
        out.append(Zone(c.id, f"{rc.base_url}vessel_inradius?{q}"))
    return out


def myshiptracking_zones(cfg: ChokepointsConfig, rc: RestSourceConfig) -> list[Zone]:
    """La caja de cada paso y, si `include_lanes`, la de cada ruta clave."""
    boxes = [(c.id, box_of(c, cfg.ais.radius_of(c))) for c in cfg.chokepoints]
    if rc.include_lanes:
        boxes += [(ln.id, [[ln.south, ln.west], [ln.north, ln.east]]) for ln in cfg.ais.lanes]
    out = []
    for zid, ((s, w), (n, e)) in boxes:
        q = urllib.parse.urlencode(
            {
                "minlat": s,
                "maxlat": n,
                "minlon": w,
                "maxlon": e,
                "minutesBack": rc.max_age_minutes,
                "response": "extended" if rc.extended else "simple",
            }
        )
        out.append(Zone(zid, f"{rc.base_url}vessel/zone?{q}"))
    return out


def _doc(body: bytes) -> object:
    try:
        return json.loads(body)
    except ValueError as e:
        raise RestError(f"la respuesta no es JSON: {e}") from e


def parse_datalastic(
    body: bytes, now: datetime, max_age_minutes: int
) -> tuple[list[Sighting], int]:
    """(buques de carga o tanque con posición reciente, buques cobrados)."""
    doc = _doc(body)
    data = doc.get("data") if isinstance(doc, dict) else None
    vessels = data.get("vessels") if isinstance(data, dict) else None
    if not isinstance(vessels, list):
        meta = doc.get("meta") if isinstance(doc, dict) else None
        raise RestError(f"Datalastic no trajo data.vessels (meta: {meta!r})")
    out = []
    for v in vessels:
        if not isinstance(v, dict):
            continue
        mmsi, t = _mmsi(v.get("mmsi")), datalastic_ship_type(v.get("type"))
        seen = _utc(v.get("last_position_UTC"))
        if mmsi is None or t is None:
            continue
        if seen is None or now - seen > timedelta(minutes=max_age_minutes):
            continue
        out.append(
            Sighting(
                mmsi=mmsi,
                ship_type=t,
                imo=_int(v.get("imo")),
                name=_text(v.get("name")),
                length=None,
                beam=None,
                draught=None,
                destination=_text(v.get("destination")),
                eta=_utc(v.get("eta_UTC")),
                lat=_num(v.get("lat")),
                lon=_num(v.get("lon")),
                sog=_num(v.get("speed")),
                cog=_num(v.get("course")),
                heading=_int(v.get("heading")),
                nav_status=nav_status_of(v.get("navigation_status")),
            )
        )
    return out, len(vessels)


def parse_myshiptracking(
    body: bytes, now: datetime, max_age_minutes: int
) -> tuple[list[Sighting], int]:
    doc = _doc(body)
    if not isinstance(doc, dict) or doc.get("status") != "success":
        code = doc.get("code") if isinstance(doc, dict) else None
        raise RestError(f"MyShipTracking respondió un error: {code!r}")
    vessels = doc.get("data")
    if not isinstance(vessels, list):
        raise RestError("MyShipTracking no trajo data")
    out = []
    for v in vessels:
        if not isinstance(v, dict):
            continue
        mmsi = _mmsi(v.get("mmsi"))
        t = _int(v.get("ais_type"))
        if t is None or t == 0:
            t = {7: 70, 8: 80}.get(_int(v.get("vtype")) or -1)
        seen = _utc(v.get("received"))
        if mmsi is None or t is None:
            continue
        if seen is None or now - seen > timedelta(minutes=max_age_minutes):
            continue
        a, b, c, d = (_dim(v.get(k)) for k in ("size_a", "size_b", "size_c", "size_d"))
        out.append(
            Sighting(
                mmsi=mmsi,
                ship_type=t,
                imo=_int(v.get("imo")),
                name=_text(v.get("vessel_name")),
                length=float(a + b) if a and b else None,
                beam=float(c + d) if c and d else None,
                draught=_num(v.get("draught")),
                destination=_text(v.get("destination")),
                eta=_utc(v.get("eta")),
                lat=_num(v.get("lat")),
                lon=_num(v.get("lng")),
                sog=_num(v.get("speed")),
                cog=_num(v.get("course")),
                heading=None,
                nav_status=nav_status_of(v.get("nav_status")),
            )
        )
    return out, len(vessels)


ZONES = {"datalastic": datalastic_zones, "myshiptracking": myshiptracking_zones}
PARSE = {"datalastic": parse_datalastic, "myshiptracking": parse_myshiptracking}


def auth_headers(source: str, key: str) -> dict[str, str]:
    if source == "datalastic":
        return {"x-api-key": key, "Accept": "application/json"}
    return {"Authorization": f"Bearer {key}", "Accept": "application/json"}


@dataclass
class CreditLedger:
    """Créditos gastados por fuente y día UTC, en un JSON chico. Solo guarda los últimos días."""

    path: Path
    used: dict[str, dict[str, int]] = field(default_factory=dict)
    last_cost: dict[str, int] = field(default_factory=dict)

    @classmethod
    def load(cls, path: Path) -> "CreditLedger":
        try:
            raw = json.loads(path.read_text())
        except (OSError, ValueError):
            raw = {}
        used = {
            d: {s: int(n) for s, n in v.items() if isinstance(n, int)}
            for d, v in (raw.items() if isinstance(raw, dict) else [])
            if isinstance(v, dict)
        }
        return cls(path, used)

    def spent(self, source: str, day: date) -> int:
        return self.used.get(day.isoformat(), {}).get(source, 0)

    def add(self, source: str, day: date, n: int) -> None:
        d = self.used.setdefault(day.isoformat(), {})
        d[source] = d.get(source, 0) + n
        for old in sorted(self.used)[:-7]:
            del self.used[old]
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_suffix(".tmp")
        tmp.write_text(json.dumps(self.used, sort_keys=True))
        tmp.replace(self.path)


@dataclass
class PollReport:
    zones: int = 0
    skipped: int = 0
    vessels: int = 0
    credits: int = 0
    kept: int = 0


def poll_once(
    cfg: ChokepointsConfig,
    source: str,
    key: str,
    opener: Opener,
    tracker: Tracker,
    ledger: CreditLedger,
    now: datetime,
    log: Log,
) -> PollReport:
    """Una vuelta por todas las zonas de `source`, sin pasarse del tope de créditos del día.
    Si una zona falla, se corta la vuelta con `RestError` (lo ya leído queda en el tracker)."""
    rc = cfg.ais.rest[source]
    rep = PollReport()
    for z in ZONES[source](cfg, rc):
        left = rc.max_credits_per_day - ledger.spent(source, now.date())
        estimate = ledger.last_cost.get(z.zone_id, 0)
        if left <= 0 or estimate > left:
            rep.skipped += 1
            continue
        req = urllib.request.Request(z.url, headers=auth_headers(source, key))  # noqa: S310
        try:
            body = opener(req, rc.timeout_secs)
        except OSError as e:
            raise RestError(f"{source} {z.zone_id}: {type(e).__name__}: {e}") from e
        sightings, charged = PARSE[source](body, now, rc.max_age_minutes)
        cost = charged * rc.credits_per_vessel
        ledger.add(source, now.date(), cost)
        ledger.last_cost[z.zone_id] = cost
        rep.zones += 1
        rep.vessels += charged
        rep.credits += cost
        for s in sightings:
            tracker.add_static(
                s.mmsi,
                s.ship_type,
                imo=s.imo,
                name=s.name,
                length=s.length,
                beam=s.beam,
                draught=s.draught,
                destination=s.destination,
                eta=s.eta,
                at=now,
            )
            p = tracker.add_position(
                s.mmsi,
                s.lat,
                s.lon,
                sog=s.sog,
                cog=s.cog,
                heading=s.heading,
                nav_status=s.nav_status,
                at=now,
            )
            rep.kept += p is not None
    if rep.zones:
        tracker.last_message_at = now
    if rep.skipped:
        log(
            f"ais {source}: {rep.skipped} zonas sin consultar por el tope de "
            f"{rc.max_credits_per_day} créditos por día "
            f"({ledger.spent(source, now.date())} gastados)"
        )
    return rep


def credits_path(cfg: ChokepointsConfig) -> Path:
    return Path(cfg.ais.credits_file).expanduser()
