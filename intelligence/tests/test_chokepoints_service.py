"""Servicio de AISStream (ADR 0022 fase 2, #1016): reconexión y guardado por lotes. Sin red."""

import asyncio
import json
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from cfds_intel.chokepoints.ais import AisPosition, Socket, Static
from cfds_intel.chokepoints.config import load_config
from cfds_intel.chokepoints.service import serve
from cfds_intel.chokepoints.status import Feed

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "chokepoints.toml").read_text())
T0 = datetime(2026, 11, 30, 18, 0, tzinfo=UTC)
KEY = "test-key-not-real-1234"


def static(mmsi: int) -> bytes:
    return json.dumps(
        {
            "MessageType": "ShipStaticData",
            "MetaData": {"MMSI": mmsi},
            "Message": {"ShipStaticData": {"Type": 84, "Name": "X"}},
        }
    ).encode()


def position(mmsi: int) -> bytes:
    return json.dumps(
        {
            "MessageType": "PositionReport",
            "MetaData": {"MMSI": mmsi},
            "Message": {"PositionReport": {"Latitude": 26.5, "Longitude": 56.5}},
        }
    ).encode()


class Sock:
    """Entrega sus mensajes y después se corta (como un cierre del servidor)."""

    def __init__(self, frames: list[bytes]) -> None:
        self.frames = frames
        self.sent: list[str] = []

    async def send(self, message: str) -> None:
        self.sent.append(message)

    async def recv(self) -> bytes:
        await asyncio.sleep(0)
        if self.frames:
            return self.frames.pop(0)
        raise ConnectionError("cerrado por el servidor")


class Sink:
    def __init__(self, fail_first: bool = False) -> None:
        self.saved: list[AisPosition] = []
        self.statics: list[Static] = []
        self.fail_first = fail_first

    def save(self, rows: list[AisPosition], statics: list[Static], now: datetime) -> int:
        if self.fail_first and rows:
            self.fail_first = False
            raise OSError("base caída")
        self.saved += rows
        self.statics += statics
        return len(rows)

    def status(self, now: datetime, feed: Feed, source: str = "aisstream") -> None:
        return None


def connector(socks: list[Sock | Exception]) -> Any:
    @asynccontextmanager
    async def connect(url: str) -> AsyncIterator[Socket]:
        s = socks.pop(0)
        if isinstance(s, Exception):
            raise s
        yield s

    return connect


def test_se_reconecta_con_espera_creciente_y_guarda_lo_pendiente() -> None:
    socks: list[Sock | Exception] = [
        Sock([static(538000001), position(538000001)]),
        OSError("sin red"),
        Sock([static(538000002), position(538000002)]),
    ]
    sink = Sink()
    logs: list[str] = []
    sleeps: list[float] = []

    async def sleep(s: float) -> None:
        sleeps.append(s)

    asyncio.run(
        serve(CFG, KEY, connector(socks), sink, lambda: T0, logs.append, sleep, max_sessions=3)
    )
    assert [p.mmsi for p in sink.saved] == ["538000001", "538000002"]
    # Después de recibir datos la espera vuelve al mínimo; tras un intento fallido, se duplica.
    assert sleeps == [CFG.ais.reconnect_min_secs, CFG.ais.reconnect_min_secs * 2]
    assert any("sin red" in m for m in logs)
    assert all(KEY not in m for m in logs)


def test_si_la_base_falla_reintenta_sin_perder_filas() -> None:
    socks: list[Sock | Exception] = [Sock([static(538000003), position(538000003)]), Sock([])]
    sink = Sink(fail_first=True)
    logs: list[str] = []

    async def sleep(s: float) -> None:
        return None

    asyncio.run(
        serve(CFG, KEY, connector(socks), sink, lambda: T0, logs.append, sleep, max_sessions=2)
    )
    assert [p.mmsi for p in sink.saved] == ["538000003"]
    assert [s.mmsi for s in sink.statics] == ["538000003"]
    assert any("no se pudo guardar" in m for m in logs)


def test_la_clave_no_sale_en_el_log_de_un_corte() -> None:
    socks: list[Sock | Exception] = [OSError(f"rechazada {KEY}")]
    logs: list[str] = []

    async def sleep(s: float) -> None:
        return None

    asyncio.run(
        serve(CFG, KEY, connector(socks), Sink(), lambda: T0, logs.append, sleep, max_sessions=1)
    )
    assert any("[REDACTED]" in m for m in logs) and all(KEY not in m for m in logs)
