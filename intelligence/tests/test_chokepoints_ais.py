"""Cliente de AISStream de la fase 2 (ADR 0022, #1000): apagado sin clave y sin guardar nada.

Sin red: los mensajes son inventados con la forma de https://aisstream.io/documentation.
"""

import asyncio
import json
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import asdict
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.chokepoints.__main__ import main
from cfds_intel.chokepoints.ais import AisError, Socket, Tracker, run, subscription, zone_of
from cfds_intel.chokepoints.config import ChokepointConfigError, load_config

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "chokepoints.toml").read_text()
CFG = load_config(TEXT)
T0 = datetime(2026, 11, 30, 18, 0, tzinfo=UTC)
HORMUZ = CFG.by_id()["chokepoint6"]
KEY = "test-key-not-real-1234"


def static(mmsi: int = 538001234, ship_type: int = 80, **kw: object) -> bytes:
    msg: dict[str, object] = {
        "Type": ship_type,
        "Name": "EXAMPLE TANKER@@@@",
        "ImoNumber": 9300001,
        "Destination": "FUJAIRAH  ",
        "MaximumStaticDraught": 14.2,
    }
    msg.update(kw)
    return json.dumps(
        {
            "MessageType": "ShipStaticData",
            "MetaData": {"MMSI": mmsi, "ShipName": "EXAMPLE TANKER"},
            "Message": {"ShipStaticData": msg},
        }
    ).encode()


def position(
    mmsi: int = 538001234,
    lat: float = 26.5,
    lon: float = 56.5,
    sog: float = 11.3,
    cog: float = 290.0,
) -> bytes:
    return json.dumps(
        {
            "MessageType": "PositionReport",
            "MetaData": {"MMSI": mmsi, "Latitude": lat, "Longitude": lon},
            "Message": {
                "PositionReport": {"Latitude": lat, "Longitude": lon, "Sog": sog, "Cog": cog}
            },
        }
    ).encode()


def test_subscription_una_caja_lat_lon_por_paso() -> None:
    sub = json.loads(subscription(CFG, KEY))
    assert sub["APIKey"] == KEY
    assert sub["FilterMessageTypes"] == ["PositionReport", "ShipStaticData"]
    assert len(sub["BoundingBoxes"]) == len(CFG.chokepoints)
    (lat1, lon1), (lat2, lon2) = sub["BoundingBoxes"][0]
    assert (lat1, lon1) == (HORMUZ.lat - 1, HORMUZ.lon - 1)
    assert (lat2, lon2) == (HORMUZ.lat + 1, HORMUZ.lon + 1)


def test_zone_of() -> None:
    assert zone_of(CFG, 26.5, 56.5) == HORMUZ
    assert zone_of(CFG, 0.0, 0.0) is None


def test_posicion_solo_de_buque_tanque_ya_identificado() -> None:
    t = Tracker(CFG)
    assert t.feed(position(), T0) is None  # todavía no se sabe el tipo
    assert t.feed(static(), T0) is None
    p = t.feed(position(), T0)
    assert p is not None
    assert (p.mmsi, p.imo, p.name, p.destination, p.ship_type) == (
        "538001234",
        9300001,
        "EXAMPLE TANKER",
        "FUJAIRAH",
        80,
    )
    assert (p.chokepoint_id, p.sog, p.cog, p.draught, p.available_at) == (
        "chokepoint6",
        11.3,
        290.0,
        14.2,
        T0,
    )
    schema = json.loads((ROOT / "contracts" / "vessel_position.v1.schema.json").read_text())
    doc = asdict(p) | {"available_at": "2026-11-30T18:00:00Z"}
    Draft202012Validator(schema).validate(doc)


def test_otros_tipos_y_fuera_de_zona_no_cuentan() -> None:
    t = Tracker(CFG)
    t.feed(static(mmsi=111111111, ship_type=70), T0)  # carguero
    assert t.feed(position(mmsi=111111111), T0) is None
    t.feed(static(), T0)
    assert t.feed(position(lat=0.0, lon=0.0), T0) is None
    # Un buque que cambia a otro tipo deja de contar.
    t.feed(static(ship_type=30), T0)
    assert t.feed(position(), T0) is None


def test_una_posicion_por_buque_cada_sample_minutes() -> None:
    t = Tracker(CFG)
    t.feed(static(), T0)
    assert t.feed(position(), T0) is not None
    assert t.feed(position(), T0 + timedelta(minutes=14)) is None
    assert t.feed(position(), T0 + timedelta(minutes=15)) is not None
    assert t.summary()["chokepoint6"] == 1


def test_valores_no_disponibles_quedan_null() -> None:
    t = Tracker(CFG)
    t.feed(static(ImoNumber=0, MaximumStaticDraught=0, Name="", Destination=None), T0)
    p = t.feed(position(sog=102.3, cog=360.0), T0)
    assert p is not None
    assert (p.imo, p.draught, p.name, p.destination, p.sog, p.cog) == (None,) * 6


@pytest.mark.parametrize("raw", [b"no json", b"[]", b'{"error": "Api Key Is Not Valid"}'])
def test_mensaje_raro_o_error_falla(raw: bytes) -> None:
    with pytest.raises(AisError):
        Tracker(CFG).feed(raw, T0)


def test_mensajes_desconocidos_se_ignoran() -> None:
    t = Tracker(CFG)
    ok = {"MessageType": "SubscriptionConfirmation", "Message": {"CompressionEnabled": True}}
    assert t.feed(json.dumps(ok), T0) is None
    assert t.seen == 0


def test_hora_sin_zona_falla() -> None:
    with pytest.raises(ValueError):
        Tracker(CFG).feed(static(), datetime(2026, 11, 30))


class FakeSocket:
    def __init__(self, frames: list[bytes]) -> None:
        self.frames = frames
        self.sent: list[str] = []

    async def send(self, message: str) -> None:
        self.sent.append(message)

    async def recv(self) -> bytes:
        if self.frames:
            return self.frames.pop(0)
        await asyncio.sleep(10)
        raise AssertionError("no tenía que llegar acá")


def fake_connect(sock: FakeSocket) -> object:
    @asynccontextmanager
    async def connect(url: str) -> AsyncIterator[Socket]:
        assert url == "wss://stream.aisstream.io/v0/stream"
        yield sock

    return connect


def test_run_suscribe_primero_y_corta_a_tiempo() -> None:
    sock = FakeSocket([static(), position()])
    t = asyncio.run(run(CFG, KEY, 1, fake_connect(sock), lambda: T0))  # type: ignore[arg-type]
    assert json.loads(sock.sent[0])["APIKey"] == KEY
    assert len(sock.sent) == 1
    assert t.summary()["chokepoint6"] == 1


def test_main_sin_clave_no_se_conecta(capsys: pytest.CaptureFixture[str]) -> None:
    def no_ws(url: str) -> object:
        raise AssertionError("no tenía que conectarse")

    rc = main(["x", "ais"], env={"CFDS_DATA_MACHINE": "1"}, ws_connect=no_ws)  # type: ignore[arg-type]
    assert rc == 0 and "apagado" in capsys.readouterr().out


def test_main_ais_fuera_de_la_maquina_de_datos() -> None:
    assert main(["x", "ais"], env={"AISSTREAM_API_KEY": KEY}) == 2


@pytest.mark.parametrize(
    "args", [["ais", "--seconds", "0"], ["ais", "--seconds", "99999"], ["ais", "x"]]
)
def test_main_ais_uso(args: list[str]) -> None:
    env = {"CFDS_DATA_MACHINE": "1", "AISSTREAM_API_KEY": KEY}
    assert main(["x", *args], env=env) == 2


def test_main_ais_resume_y_tapa_la_clave(capsys: pytest.CaptureFixture[str]) -> None:
    env = {"CFDS_DATA_MACHINE": "1", "AISSTREAM_API_KEY": KEY}
    sock = FakeSocket([static(), position()])
    rc = main(["x", "ais", "--seconds", "1"], env=env, ws_connect=fake_connect(sock))  # type: ignore[arg-type]
    out = capsys.readouterr().out
    assert rc == 0 and "no se guardó nada" in out and "Estrecho de Ormuz 1" in out

    bad = FakeSocket([json.dumps({"error": f"bad key {KEY}"}).encode()])
    rc = main(["x", "ais", "--seconds", "1"], env=env, ws_connect=fake_connect(bad))  # type: ignore[arg-type]
    err = capsys.readouterr().err
    assert rc == 1 and KEY not in err and "[REDACTED]" in err


def test_config_ais_invalida() -> None:
    with pytest.raises(ChokepointConfigError):
        load_config(TEXT.replace('url = "wss://', 'url = "ws://'))
    with pytest.raises(ChokepointConfigError):
        load_config(TEXT.replace("ship_type_min = 80", "ship_type_min = 70"))
