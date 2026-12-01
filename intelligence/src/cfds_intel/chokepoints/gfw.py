"""Presencia diaria de buques de Global Fishing Watch por paso (ADR 0025 §1, #1106).

Conjunto «AIS vessel presence» (`public-global-presence:latest`), API 4Wings, endpoint report,
según la documentación oficial leída el 01-12-2026 (los detalles están en `[gfw]` de
`config/chokepoints.toml`). Por cada paso (y cada ruta clave si `include_lanes`) se pide un
reporte diario, celdas de 0,1°, de los últimos `days_back` días, con la caja del paso como
polígono. GFW publica con 72 a 96 h de atraso y completa los días tarde: cada corrida vuelve a
pedir esos días y guarda una versión nueva de un día solo si sus celdas cambiaron.

Anti look-ahead: `available_at` = hora en que terminó nuestra descarga, nunca la fecha del dato.
Un día que no terminó (hoy o después) es un error de la respuesta. Una fila rara hace fallar esa
zona entera: no se guarda nada a medias ni se inventa un valor. Sin `GFW_API_KEY` no se pide nada.
La clave va solo en el encabezado `Authorization` y nunca se imprime. Licencia CC BY-NC 4.0:
uso no comercial; la UI muestra «Powered by Global Fishing Watch» con enlace.
"""

import json
import math
import time
import urllib.parse
import urllib.request
from collections import defaultdict
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from datetime import date, datetime, timedelta

import psycopg

from cfds_intel.chokepoints.ais import box_of
from cfds_intel.chokepoints.config import ChokepointsConfig

Opener = Callable[[urllib.request.Request, int], bytes]
Log = Callable[[str], None]
Cell = tuple[float, float]


class GfwError(RuntimeError):
    """GFW respondió un error o algo que no es el reporte documentado."""


@dataclass(frozen=True)
class GfwZone:
    zone_id: str
    chokepoint_id: str | None
    south: float
    west: float
    north: float
    east: float

    def geojson(self) -> dict[str, object]:
        s, w, n, e = self.south, self.west, self.north, self.east
        return {"type": "Polygon", "coordinates": [[[w, s], [e, s], [e, n], [w, n], [w, s]]]}


@dataclass(frozen=True)
class PresenceCell:
    """Una fila de `chokepoint_presence_days` (contrato `chokepoint_presence_day.v1`)."""

    zone_id: str
    chokepoint_id: str | None
    date: date
    lat: float
    lon: float
    hours: float
    vessels: int
    vessel_types: str
    dataset: str
    available_at: datetime


def zones(cfg: ChokepointsConfig) -> list[GfwZone]:
    out = []
    for c in cfg.chokepoints:
        (s, w), (n, e) = box_of(c, cfg.ais.radius_of(c))
        out.append(GfwZone(c.id, c.id, s, w, n, e))
    if cfg.gfw.include_lanes:
        out += [GfwZone(ln.id, None, ln.south, ln.west, ln.north, ln.east) for ln in cfg.ais.lanes]
    return out


def type_filter(cfg: ChokepointsConfig) -> str:
    return "vessel_type in (" + ", ".join(f"'{t}'" for t in cfg.gfw.vessel_types) + ")"


def report_url(cfg: ChokepointsConfig, start: date, end: date) -> str:
    g = cfg.gfw
    params = {
        "spatial-resolution": g.spatial_resolution,
        "temporal-resolution": "DAILY",
        "group-by": "GEARTYPE",
        "datasets[0]": g.dataset,
        "filters[0]": type_filter(cfg),
        "date-range": f"{start.isoformat()},{end.isoformat()}",
        "format": "JSON",
    }
    return f"{g.report_url}?{urllib.parse.urlencode(params)}"


def request(cfg: ChokepointsConfig, key: str, url: str, zone: GfwZone) -> urllib.request.Request:
    return urllib.request.Request(  # noqa: S310 (https, validado en load_config)
        url,
        data=json.dumps({"geojson": zone.geojson()}).encode(),
        method="POST",
        headers={
            "Authorization": f"Bearer {key}",
            "Content-Type": "application/json",
            "Accept": "application/json",
            "User-Agent": cfg.gfw.user_agent,
        },
    )


def _num(v: object, what: str) -> float:
    if isinstance(v, bool) or not isinstance(v, int | float) or not math.isfinite(v):
        raise GfwError(f"{what} inválido: {v!r}")
    return float(v)


def parse_report(
    cfg: ChokepointsConfig, body: bytes, zone: GfwZone, available_at: datetime
) -> list[PresenceCell]:
    """Las celdas del reporte, sumando los tipos pedidos en cada (día, celda)."""
    try:
        doc = json.loads(body)
    except ValueError as e:
        raise GfwError(f"la respuesta no es JSON: {e}") from e
    if not isinstance(doc, dict) or not isinstance(doc.get("entries"), list):
        msgs = doc.get("messages") if isinstance(doc, dict) else None
        raise GfwError(f"GFW no trajo 'entries' (mensajes: {msgs!r})")
    wanted = set(cfg.gfw.vessel_types)
    hours: dict[tuple[date, Cell], float] = defaultdict(float)
    vessels: dict[tuple[date, Cell], int] = defaultdict(int)
    datasets: set[str] = set()
    for entry in doc["entries"]:
        if not isinstance(entry, dict):
            raise GfwError("una entrada no es un objeto")
        for dataset, rows in entry.items():
            if not isinstance(rows, list):
                raise GfwError(f"{dataset}: las filas no son una lista")
            datasets.add(str(dataset)[:100])
            for r in rows:
                if not isinstance(r, dict):
                    raise GfwError("una fila no es un objeto")
                kind = r.get("vessel_type", r.get("geartype"))
                if isinstance(kind, str) and kind.lower() not in wanted:
                    continue
                try:
                    day = date.fromisoformat(str(r.get("date")))
                except ValueError as e:
                    raise GfwError(f"fecha inválida: {r.get('date')!r}") from e
                if day >= available_at.date():
                    raise GfwError(f"día que todavía no terminó: {day}")
                lat, lon = _num(r.get("lat"), "lat"), _num(r.get("lon"), "lon")
                h, n = _num(r.get("hours"), "hours"), r.get("vesselIDs")
                if abs(lat) > 90 or abs(lon) > 180 or h < 0:
                    raise GfwError(f"celda fuera de rango: {lat}, {lon}, {h}")
                if isinstance(n, bool) or not isinstance(n, int) or n < 0:
                    raise GfwError(f"vesselIDs inválido: {n!r}")
                k = (day, (round(lat, 4), round(lon, 4)))
                hours[k] += h
                vessels[k] += n
    if len(datasets) > 1:
        raise GfwError(f"más de un conjunto en la respuesta: {sorted(datasets)}")
    ds = next(iter(datasets), cfg.gfw.dataset)
    types = ",".join(cfg.gfw.vessel_types)
    return [
        PresenceCell(
            zone.zone_id,
            zone.chokepoint_id,
            d,
            lat,
            lon,
            round(hours[(d, (lat, lon))], 4),
            vessels[(d, (lat, lon))],
            types,
            ds,
            available_at,
        )
        for d, (lat, lon) in sorted(hours)
    ]


Fingerprint = frozenset[tuple[float, float, float, int]]
DayKey = tuple[str, date]


def fingerprint(cells: Sequence[PresenceCell]) -> Fingerprint:
    return frozenset((c.lat, c.lon, round(c.hours, 2), c.vessels) for c in cells)


def plan(
    cells: Sequence[PresenceCell], latest: dict[DayKey, Fingerprint]
) -> tuple[list[PresenceCell], int, int]:
    """Qué celdas guardar: todas las de un día nuevo o cambiado. (celdas, días nuevos o
    cambiados, días iguales)."""
    by_day: dict[DayKey, list[PresenceCell]] = defaultdict(list)
    for c in cells:
        by_day[(c.zone_id, c.date)].append(c)
    out: list[PresenceCell] = []
    changed = same = 0
    for key in sorted(by_day):
        if latest.get(key) == fingerprint(by_day[key]):
            same += 1
            continue
        changed += 1
        out += by_day[key]
    return out, changed, same


def latest_fingerprints(conn: psycopg.Connection, since: date) -> dict[DayKey, Fingerprint]:
    rows = conn.execute(
        """
        SELECT p.zone_id, p.date, p.lat, p.lon, p.hours, p.vessels
        FROM chokepoint_presence_days p
        JOIN (
            SELECT zone_id, date, max(available_at) AS at
            FROM chokepoint_presence_days WHERE date >= %s GROUP BY zone_id, date
        ) last ON last.zone_id = p.zone_id AND last.date = p.date AND last.at = p.available_at
        """,
        (since,),
    ).fetchall()
    acc: dict[DayKey, set[tuple[float, float, float, int]]] = defaultdict(set)
    for zid, d, lat, lon, h, n in rows:
        acc[(zid, d)].add((round(lat, 4), round(lon, 4), round(float(h), 2), int(n)))
    return {k: frozenset(v) for k, v in acc.items()}


def insert_cells(conn: psycopg.Connection, cells: Sequence[PresenceCell]) -> int:
    """Todo o nada: una transacción por lote."""
    if not cells:
        return 0
    n = 0
    with conn.transaction(), conn.cursor() as cur:
        for c in cells:
            cur.execute(
                """
                INSERT INTO chokepoint_presence_days
                    (zone_id, chokepoint_id, date, lat, lon, hours, vessels, vessel_types,
                     dataset, available_at)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT chokepoint_presence_days_key DO NOTHING
                """,
                (
                    c.zone_id,
                    c.chokepoint_id,
                    c.date,
                    c.lat,
                    c.lon,
                    c.hours,
                    c.vessels,
                    c.vessel_types,
                    c.dataset,
                    c.available_at,
                ),
            )
            n += cur.rowcount
    return n


def purge(conn: psycopg.Connection, retention_days: int, today: date) -> int:
    """Borra los días de datos de más de `retention_days` (nunca menos de 31)."""
    if retention_days < 31:
        raise ValueError("la retención de GFW es de al menos 31 días")
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.gfw_retention = 'on'")
        cur.execute(
            "DELETE FROM chokepoint_presence_days WHERE date < %s",
            (today - timedelta(days=retention_days),),
        )
        return cur.rowcount


@dataclass
class GfwReport:
    zones: int = 0
    failed: int = 0
    cells: int = 0
    changed_days: int = 0
    same_days: int = 0
    saved: int = 0
    purged: int = 0


def run(
    cfg: ChokepointsConfig,
    key: str,
    opener: Opener,
    conn: psycopg.Connection,
    now: Callable[[], datetime],
    log: Log,
    sleep: Callable[[float], None] = time.sleep,
) -> GfwReport:
    """Una corrida: un reporte por zona, de a uno (GFW acepta uno a la vez por clave). Una zona
    que falla se anota y se sigue con las demás."""
    rep = GfwReport()
    today = now().date()
    start = today - timedelta(days=cfg.gfw.days_back)
    url = report_url(cfg, start, today)
    latest = latest_fingerprints(conn, start)
    for i, z in enumerate(zones(cfg)):
        if i:
            sleep(cfg.gfw.min_interval_secs)
        try:
            body = opener(request(cfg, key, url, z), cfg.gfw.timeout_secs)
            cells = parse_report(cfg, body, z, now())
        except (GfwError, OSError) as e:
            rep.failed += 1
            log(f"⚠️  gfw {z.zone_id}: {type(e).__name__}: {str(e).replace(key, '[REDACTED]')}")
            continue
        todo, changed, same = plan(cells, latest)
        rep.zones += 1
        rep.cells += len(cells)
        rep.changed_days += changed
        rep.same_days += same
        rep.saved += insert_cells(conn, todo)
    rep.purged = purge(conn, cfg.gfw.retention_days, today)
    return rep
