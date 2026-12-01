"""Buques en vivo con AISStream.io, fase 2 del ADR 0022 (#1000, #1016, #1032).

Formato según https://aisstream.io/documentation (leída el 30-11 y el 01-12-2026): WebSocket
`wss://stream.aisstream.io/v0/stream` con `permessage-deflate`; dentro de 3 segundos se manda una
suscripción `{"APIKey", "BoundingBoxes": [[[lat, lon], [lat, lon]], ...], "FilterMessageTypes"}`.
Cada mensaje trae `MessageType`, `MetaData` (`MMSI`, `ShipName`, `Latitude`, `Longitude`) y el
cuerpo en `Message[MessageType]`. El tipo de buque solo viene en `ShipStaticData.Type`, así que
una posición se usa recién cuando ya se vio el `ShipStaticData` de ese MMSI con un tipo entre
`ship_type_min` y `ship_type_max`. Medidas: `Dimension {A, B, C, D}` (eslora = A + B, manga =
C + D; 0 es «no disponible»). `Eta {Month, Day, Hour, Minute}` no trae año: se toma el año que deja
la ETA más cerca de la hora de recepción (supuesto anotado en `ais_vessel_static.v1`).

La documentación no da una hora completa del mensaje: la hora es la de recepción (`available_at`).
La clave nunca se imprime (`[REDACTED]`). Guarda (con `serve`) desde el permiso de AISStream
registrado en el ADR 0022; la prueba corta (`run`) solo cuenta en memoria.
"""

import asyncio
import json
import math
from collections.abc import Callable, Mapping
from contextlib import AbstractAsyncContextManager
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from typing import Protocol

from cfds_intel.chokepoints.classify import classify
from cfds_intel.chokepoints.config import Chokepoint, ChokepointsConfig

MESSAGE_TYPES = ("PositionReport", "ShipStaticData")


class AisError(RuntimeError):
    """AISStream respondió algo que no se entiende o un error."""


def redact(text: str, key: str | None) -> str:
    return text.replace(key, "[REDACTED]") if key else text


KM_PER_DEG = 111.32
EARTH_KM = 6371.0


def box_of(c: Chokepoint, radius_km: float) -> list[list[float]]:
    """La caja [lat, lon] que contiene el círculo del paso (AISStream solo acepta cajas)."""
    dlat = radius_km / KM_PER_DEG
    dlon = radius_km / (KM_PER_DEG * max(math.cos(math.radians(c.lat)), 0.01))
    return [
        [round(max(c.lat - dlat, -90), 4), round(max(c.lon - dlon, -180), 4)],
        [round(min(c.lat + dlat, 90), 4), round(min(c.lon + dlon, 180), 4)],
    ]


def distance_km(lat1: float, lon1: float, lat2: float, lon2: float) -> float:
    """Distancia de gran círculo (haversine)."""
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp, dl = p2 - p1, math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * EARTH_KM * math.asin(min(1.0, math.sqrt(a)))


def subscription(cfg: ChokepointsConfig, key: str) -> str:
    """El mensaje de suscripción: una caja por paso y una por ruta clave, solo posiciones y datos
    estáticos."""
    boxes = [box_of(c, cfg.ais.radius_of(c)) for c in cfg.chokepoints]
    boxes += [[[ln.south, ln.west], [ln.north, ln.east]] for ln in cfg.ais.lanes]
    return json.dumps(
        {"APIKey": key, "BoundingBoxes": boxes, "FilterMessageTypes": list(MESSAGE_TYPES)}
    )


def zone_of(cfg: ChokepointsConfig, lat: float, lon: float) -> Chokepoint | None:
    """El paso más cercano cuyo radio contiene la posición, o None."""
    best: tuple[float, Chokepoint] | None = None
    for c in cfg.chokepoints:
        d = distance_km(lat, lon, c.lat, c.lon)
        if d <= cfg.ais.radius_of(c) and (best is None or d < best[0]):
            best = (d, c)
    return best[1] if best else None


def zone_for(cfg: ChokepointsConfig, lat: float, lon: float) -> tuple[str, str | None] | None:
    """(zone_id, chokepoint_id): el paso si cae en su radio; si no, la primera ruta clave."""
    c = zone_of(cfg, lat, lon)
    if c is not None:
        return c.id, c.id
    for lane in cfg.ais.lanes:
        if lane.contains(lat, lon):
            return lane.id, None
    return None


@dataclass(frozen=True)
class Static:
    """Contrato `ais_vessel_static.v1`: lo declarado más la categoría que le damos."""

    mmsi: str
    imo: int | None
    name: str | None
    ship_type: int
    length_m: float | None
    beam_m: float | None
    draught: float | None
    destination: str | None
    eta: datetime | None
    category: str
    confidence: str
    basis: str
    available_at: datetime
    source: str = "aisstream"

    def key(self) -> tuple[object, ...]:
        """Lo que, si cambia, merece una fila nueva."""
        return (
            self.imo,
            self.name,
            self.ship_type,
            self.length_m,
            self.beam_m,
            self.draught,
            self.destination,
            self.eta,
            self.category,
        )


@dataclass(frozen=True)
class AisPosition:
    """Contrato `ais_position.v1`."""

    mmsi: str
    ship_type: int
    zone_id: str
    chokepoint_id: str | None
    lat: float
    lon: float
    sog: float | None
    cog: float | None
    heading: int | None
    nav_status: int | None
    available_at: datetime
    source: str = "aisstream"


def _int(v: object) -> int | None:
    return v if isinstance(v, int) and not isinstance(v, bool) else None


def _text(v: object) -> str | None:
    if not isinstance(v, str):
        return None
    t = v.replace("@", " ").strip()
    return t[:40] or None


def _num(v: object) -> float | None:
    if isinstance(v, bool) or not isinstance(v, int | float):
        return None
    return float(v)


def _mmsi(meta: Mapping[str, object]) -> str | None:
    m = meta.get("MMSI")
    if isinstance(m, bool) or not isinstance(m, int) or not 0 < m < 1_000_000_000:
        return None
    return f"{m:09d}"


def eta_of(v: object, received_at: datetime) -> datetime | None:
    """La ETA declarada en UTC, con el año que la deja más cerca de `received_at`."""
    if not isinstance(v, dict):
        return None
    mo, d, h, mi = (_int(v.get(k)) for k in ("Month", "Day", "Hour", "Minute"))
    if mo is None or d is None or h is None or mi is None:
        return None
    if not (1 <= mo <= 12 and 1 <= d <= 31 and 0 <= h <= 23 and 0 <= mi <= 59):
        return None
    best: datetime | None = None
    for y in (received_at.year - 1, received_at.year, received_at.year + 1):
        try:
            c = datetime(y, mo, d, h, mi, tzinfo=UTC)
        except ValueError:
            continue
        if best is None or abs(c - received_at) < abs(best - received_at):
            best = c
    return best


def dims_of(v: object) -> tuple[float | None, float | None]:
    """(eslora, manga) en metros desde `Dimension`; None si falta alguna parte."""
    if not isinstance(v, dict):
        return None, None
    a, b, c, d = (max(_int(v.get(k)) or 0, 0) for k in ("A", "B", "C", "D"))
    return (float(a + b) if a and b else None, float(c + d) if c and d else None)


@dataclass
class Tracker:
    """Junta datos estáticos y posiciones, con una posición por buque cada `sample_minutes`.
    Todo en memoria hasta que el servicio lo guarda."""

    cfg: ChokepointsConfig
    source: str = "aisstream"
    statics: dict[str, Static] = field(default_factory=dict)
    last_kept: dict[str, datetime] = field(default_factory=dict)
    pending: list[AisPosition] = field(default_factory=list)
    pending_statics: list[Static] = field(default_factory=list)
    vessels: dict[str, set[str]] = field(default_factory=dict)
    seen: int = 0
    last_message_at: datetime | None = None

    def feed(self, raw: bytes | str, received_at: datetime) -> AisPosition | None:
        if received_at.tzinfo is None:
            raise ValueError("received_at tiene que tener zona horaria (UTC)")
        try:
            doc = json.loads(raw)
        except ValueError as e:
            raise AisError(f"mensaje que no es JSON: {e}") from e
        if not isinstance(doc, dict):
            raise AisError("mensaje que no es un objeto JSON")
        if "error" in doc:
            raise AisError(f"AISStream respondió un error: {doc['error']}")
        self.last_message_at = received_at
        kind = doc.get("MessageType")
        meta = doc.get("MetaData")
        body = doc.get("Message")
        if kind not in MESSAGE_TYPES or not isinstance(meta, dict) or not isinstance(body, dict):
            return None
        msg = body.get(kind)
        mmsi = _mmsi(meta)
        if not isinstance(msg, dict) or mmsi is None:
            return None
        self.seen += 1
        if kind == "ShipStaticData":
            self._static(mmsi, msg, received_at)
            return None
        return self._position(mmsi, msg, received_at)

    def _static(self, mmsi: str, msg: Mapping[str, object], at: datetime) -> None:
        t = _int(msg.get("Type"))
        if t is None:
            return
        length, beam = dims_of(msg.get("Dimension"))
        self.add_static(
            mmsi,
            t,
            imo=_int(msg.get("ImoNumber")),
            name=_text(msg.get("Name")),
            length=length,
            beam=beam,
            draught=_num(msg.get("MaximumStaticDraught")),
            destination=_text(msg.get("Destination")),
            eta=eta_of(msg.get("Eta"), at),
            at=at,
        )

    def add_static(
        self,
        mmsi: str,
        ship_type: int,
        *,
        imo: int | None,
        name: str | None,
        length: float | None,
        beam: float | None,
        draught: float | None,
        destination: str | None,
        eta: datetime | None,
        at: datetime,
    ) -> Static | None:
        """Lo declarado de un buque, venga de la fuente que venga. Fuera de los tipos de la
        config, el buque se olvida (sus posiciones no se guardan)."""
        if not self.cfg.ais.ship_type_min <= ship_type <= self.cfg.ais.ship_type_max:
            self.statics.pop(mmsi, None)
            return None
        cat = classify(self.cfg.ais.classify, ship_type, length, beam, name)
        st = Static(
            mmsi=mmsi,
            imo=imo if imo is not None and imo > 0 else None,
            name=name,
            ship_type=ship_type,
            length_m=length,
            beam_m=beam,
            draught=draught if draught is not None and draught > 0 else None,
            destination=destination,
            eta=eta,
            category=cat.category,
            confidence=cat.confidence,
            basis=cat.basis,
            available_at=at,
            source=self.source,
        )
        prev = self.statics.get(mmsi)
        self.statics[mmsi] = st
        if prev is None or prev.key() != st.key():
            self.pending_statics.append(st)
        return st

    def _position(self, mmsi: str, msg: Mapping[str, object], at: datetime) -> AisPosition | None:
        return self.add_position(
            mmsi,
            _num(msg.get("Latitude")),
            _num(msg.get("Longitude")),
            sog=_num(msg.get("Sog")),
            cog=_num(msg.get("Cog")),
            heading=_int(msg.get("TrueHeading")),
            nav_status=_int(msg.get("NavigationalStatus")),
            at=at,
        )

    def add_position(
        self,
        mmsi: str,
        lat: float | None,
        lon: float | None,
        *,
        sog: float | None,
        cog: float | None,
        heading: int | None,
        nav_status: int | None,
        at: datetime,
    ) -> AisPosition | None:
        """Una posición, venga de la fuente que venga: solo de un buque ya identificado, dentro
        de un paso o de una ruta, y una cada `sample_minutes` como mucho."""
        st = self.statics.get(mmsi)
        if st is None or lat is None or lon is None or abs(lat) > 90 or abs(lon) > 180:
            return None
        zone = zone_for(self.cfg, lat, lon)
        if zone is None:
            return None
        prev = self.last_kept.get(mmsi)
        if prev is not None and at - prev < timedelta(minutes=self.cfg.ais.sample_minutes):
            return None
        hd, ns = heading, nav_status
        pos = AisPosition(
            mmsi=mmsi,
            ship_type=st.ship_type,
            zone_id=zone[0],
            chokepoint_id=zone[1],
            lat=lat,
            lon=lon,
            sog=sog if sog is not None and 0 <= sog <= 102.2 else None,
            cog=cog if cog is not None and 0 <= cog < 360 else None,
            heading=hd if hd is not None and 0 <= hd <= 359 else None,
            nav_status=ns if ns is not None and 0 <= ns <= 15 else None,
            available_at=at,
            source=self.source,
        )
        self.last_kept[mmsi] = at
        self.pending.append(pos)
        self.vessels.setdefault(zone[0], set()).add(mmsi)
        return pos

    def drain(self) -> list[AisPosition]:
        """Las posiciones juntadas desde la última vez, para guardarlas."""
        out, self.pending = self.pending, []
        return out

    def drain_statics(self) -> list[Static]:
        out, self.pending_statics = self.pending_statics, []
        return out

    def summary(self) -> dict[str, int]:
        """Buques distintos por paso y por ruta (solo para mostrar al final de la prueba)."""
        ids = [c.id for c in self.cfg.chokepoints] + [ln.id for ln in self.cfg.ais.lanes]
        return {i: len(self.vessels.get(i, ())) for i in ids}


async def run(
    cfg: ChokepointsConfig,
    key: str,
    seconds: int,
    connect: "Connect",
    now: "Clock",
) -> Tracker:
    """Escucha `seconds` segundos y devuelve lo juntado. No escribe en ningún lado."""
    tracker = Tracker(cfg)
    deadline = asyncio.get_running_loop().time() + seconds
    async with connect(cfg.ais.url) as ws:
        await ws.send(subscription(cfg, key))
        while (left := deadline - asyncio.get_running_loop().time()) > 0:
            try:
                raw = await asyncio.wait_for(ws.recv(), timeout=left)
            except TimeoutError:
                break
            tracker.feed(raw, now())
    return tracker


class Socket(Protocol):
    async def send(self, message: str) -> None: ...
    async def recv(self) -> bytes | str: ...


Connect = Callable[[str], AbstractAsyncContextManager[Socket]]
Clock = Callable[[], datetime]
