"""Lectura de IMF PortWatch, `Daily_Chokepoints_Data` (ADR 0022 §1 y §4).

Usa la consulta estándar de ArcGIS REST (`<service_url>/query`, respuesta JSON con `features` y
`exceededTransferLimit`), paginada por `ObjectId`. El día sale de los enteros `year`, `month` y
`day` de la fila. Una fila rara (campo faltante, negativo, paso o nombre que no coincide con la
config) hace fallar la corrida entera: no se guarda nada a medias ni se inventa un valor.
"""

import json
import time
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, date, datetime

from cfds_intel.chokepoints.config import ChokepointsConfig

Opener = Callable[[urllib.request.Request, int], bytes]
FIELDS = ("portid", "portname", "year", "month", "day", "n_tanker", "n_total", "capacity_tanker")


class PortWatchError(RuntimeError):
    """PortWatch respondió un error o algo que no es la tabla esperada."""


@dataclass(frozen=True)
class TransitDay:
    """Una fila de `chokepoint_transit_days` (contrato `chokepoint_transit_day.v1`)."""

    chokepoint_id: str
    portname: str
    date: date
    n_tanker: int
    n_total: int
    capacity_tanker: int
    available_at: datetime
    source_url: str


def query_url(cfg: ChokepointsConfig, from_year: int, offset: int) -> str:
    ids = ",".join(f"'{c.id}'" for c in cfg.chokepoints)
    params = {
        "where": f"portid IN ({ids}) AND year >= {from_year}",
        "outFields": ",".join(FIELDS),
        "orderByFields": "ObjectId",
        "resultOffset": str(offset),
        "resultRecordCount": str(cfg.portwatch.page_size),
        "returnGeometry": "false",
        "f": "json",
    }
    return f"{cfg.portwatch.service_url}/query?{urllib.parse.urlencode(params)}"


def _count(v: object, field: str) -> int:
    if isinstance(v, bool) or not isinstance(v, int) or v < 0:
        raise PortWatchError(f"{field} inválido: {v!r}")
    return v


def parse_page(
    cfg: ChokepointsConfig, body: bytes, available_at: datetime
) -> tuple[list[TransitDay], bool]:
    """Filas de una página y si quedan más (`exceededTransferLimit`)."""
    try:
        doc = json.loads(body)
    except ValueError as e:
        raise PortWatchError(f"la respuesta no es JSON: {e}") from e
    if not isinstance(doc, dict):
        raise PortWatchError("la respuesta no es un objeto JSON")
    if "error" in doc:
        raise PortWatchError(f"PortWatch respondió un error: {doc['error']}")
    feats = doc.get("features")
    if not isinstance(feats, list):
        raise PortWatchError("la respuesta no trae 'features'")
    known = cfg.by_id()
    out: list[TransitDay] = []
    for f in feats:
        a = f.get("attributes") if isinstance(f, dict) else None
        if not isinstance(a, dict):
            raise PortWatchError("una fila no trae 'attributes'")
        cid = a.get("portid")
        cp = known.get(cid) if isinstance(cid, str) else None
        if cp is None:
            raise PortWatchError(f"paso que no está en la config: {cid!r}")
        if a.get("portname") != cp.portname:
            raise PortWatchError(
                f"{cid}: portname {a.get('portname')!r}, se esperaba {cp.portname!r}"
            )
        try:
            day = date(
                _count(a.get("year"), "year"),
                _count(a.get("month"), "month"),
                _count(a.get("day"), "day"),
            )
        except ValueError as e:
            raise PortWatchError(f"{cid}: fecha inválida: {e}") from e
        out.append(
            TransitDay(
                chokepoint_id=cp.id,
                portname=cp.portname,
                date=day,
                n_tanker=_count(a.get("n_tanker"), "n_tanker"),
                n_total=_count(a.get("n_total"), "n_total"),
                capacity_tanker=_count(a.get("capacity_tanker"), "capacity_tanker"),
                available_at=available_at,
                source_url=cfg.portwatch.service_url,
            )
        )
    more = doc.get("exceededTransferLimit") is True
    if more and not feats:
        raise PortWatchError("exceededTransferLimit sin filas: la paginación no avanza")
    return out, more


def fetch_days(
    cfg: ChokepointsConfig,
    from_year: int,
    opener: Opener,
    now: Callable[[], datetime] = lambda: datetime.now(UTC),
    sleep: Callable[[float], None] = time.sleep,
    max_pages: int = 200,
) -> list[TransitDay]:
    """Todas las filas desde `from_year`. `available_at` = hora en que terminó la descarga."""
    pages: list[list[TransitDay]] = []
    offset = 0
    started = now()
    for i in range(max_pages):
        if i:
            sleep(cfg.portwatch.min_interval_secs)
        req = urllib.request.Request(  # noqa: S310 (https, validado en load_config)
            query_url(cfg, from_year, offset),
            headers={"User-Agent": cfg.portwatch.user_agent, "Accept": "application/json"},
        )
        rows, more = parse_page(cfg, opener(req, cfg.portwatch.timeout_secs), started)
        pages.append(rows)
        offset += len(rows)
        if not more:
            break
    else:
        raise PortWatchError(f"más de {max_pages} páginas: se corta sin guardar")
    done = now()
    return [
        TransitDay(
            r.chokepoint_id,
            r.portname,
            r.date,
            r.n_tanker,
            r.n_total,
            r.capacity_tanker,
            done,
            r.source_url,
        )
        for page in pages
        for r in page
    ]
