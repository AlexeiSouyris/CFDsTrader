"""Buques tanque en vivo con AISStream.io, fase 2 del ADR 0022 (#1000, #1016).

Formato según https://aisstream.io/documentation (leída el 30-11-2026): WebSocket
`wss://stream.aisstream.io/v0/stream` con `permessage-deflate`; dentro de 3 segundos se manda una
suscripción `{"APIKey", "BoundingBoxes": [[[lat, lon], [lat, lon]], ...], "FilterMessageTypes"}`.
Cada mensaje trae `MessageType`, `MetaData` (`MMSI`, `ShipName`, `Latitude`, `Longitude`) y el
cuerpo en `Message[MessageType]`. El tipo de buque solo viene en `ShipStaticData.Type`, así que
una posición se usa recién cuando ya se vio el `ShipStaticData` de ese MMSI con tipo 80 a 89.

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
from datetime import datetime, timedelta
from typing import Protocol

from cfds_intel.chokepoints.config import Chokepoint, ChokepointsConfig

MESSAGE_TYPES = ("PositionReport", "ShipStaticData")


class AisError(RuntimeError):
    """AISStream respondió algo que no se entiende o un error."""


def redact(text: str, key: str | None) -> str:
    return text.replace(key, "[REDACTED]") if key else text


KM_PER_DEG = 111.32
EARTH_KM = 6371.0


def _box(c: Chokepoint, radius_km: float) -> list[list[float]]:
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
    """El mensaje de suscripción: una caja por paso, solo posiciones y datos estáticos."""
    boxes = [_box(c, cfg.ais.radius_of(c)) for c in cfg.chokepoints]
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


@dataclass(frozen=True)
class Static:
    ship_type: int
    imo: int | None
    name: str | None
    destination: str | None
    draught: float | None


@dataclass(frozen=True)
class VesselPosition:
    """Contrato `vessel_position.v1`. Hoy solo vive en memoria."""

    mmsi: str
    imo: int | None
    name: str | None
    ship_type: int
    chokepoint_id: str
    lat: float
    lon: float
    sog: float | None
    cog: float | None
    draught: float | None
    destination: str | None
    available_at: datetime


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


@dataclass
class Tracker:
    """Junta datos estáticos y posiciones de buques tanque, con una posición por buque cada
    `sample_minutes`. Todo en memoria."""

    cfg: ChokepointsConfig
    statics: dict[str, Static] = field(default_factory=dict)
    last_kept: dict[str, datetime] = field(default_factory=dict)
    pending: list[VesselPosition] = field(default_factory=list)
    vessels: dict[str, set[str]] = field(default_factory=dict)
    seen: int = 0

    def feed(self, raw: bytes | str, received_at: datetime) -> VesselPosition | None:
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
            self._static(mmsi, msg)
            return None
        return self._position(mmsi, msg, received_at)

    def _static(self, mmsi: str, msg: Mapping[str, object]) -> None:
        t = msg.get("Type")
        if isinstance(t, bool) or not isinstance(t, int):
            return
        if not self.cfg.ais.ship_type_min <= t <= self.cfg.ais.ship_type_max:
            self.statics.pop(mmsi, None)
            return
        imo = msg.get("ImoNumber")
        draught = _num(msg.get("MaximumStaticDraught"))
        self.statics[mmsi] = Static(
            ship_type=t,
            imo=imo if isinstance(imo, int) and not isinstance(imo, bool) and imo > 0 else None,
            name=_text(msg.get("Name")),
            destination=_text(msg.get("Destination")),
            draught=draught if draught is not None and draught > 0 else None,
        )

    def _position(
        self, mmsi: str, msg: Mapping[str, object], at: datetime
    ) -> VesselPosition | None:
        st = self.statics.get(mmsi)
        lat, lon = _num(msg.get("Latitude")), _num(msg.get("Longitude"))
        if st is None or lat is None or lon is None or abs(lat) > 90 or abs(lon) > 180:
            return None
        zone = zone_of(self.cfg, lat, lon)
        if zone is None:
            return None
        prev = self.last_kept.get(mmsi)
        if prev is not None and at - prev < timedelta(minutes=self.cfg.ais.sample_minutes):
            return None
        sog, cog = _num(msg.get("Sog")), _num(msg.get("Cog"))
        pos = VesselPosition(
            mmsi=mmsi,
            imo=st.imo,
            name=st.name,
            ship_type=st.ship_type,
            chokepoint_id=zone.id,
            lat=lat,
            lon=lon,
            sog=sog if sog is not None and 0 <= sog <= 102.2 else None,
            cog=cog if cog is not None and 0 <= cog < 360 else None,
            draught=st.draught,
            destination=st.destination,
            available_at=at,
        )
        self.last_kept[mmsi] = at
        self.pending.append(pos)
        self.vessels.setdefault(zone.id, set()).add(mmsi)
        return pos

    def drain(self) -> list[VesselPosition]:
        """Lo juntado desde la última vez, para guardarlo."""
        out, self.pending = self.pending, []
        return out

    def summary(self) -> dict[str, int]:
        """Buques tanque distintos por paso (solo para mostrar al final de la prueba)."""
        return {c.id: len(self.vessels.get(c.id, ())) for c in self.cfg.chokepoints}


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
