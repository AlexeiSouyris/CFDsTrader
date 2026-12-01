"""Fuentes AIS pagas por REST (ADR 0025, #1105): Datalastic y MyShipTracking. Sin red.

Las respuestas son inventadas con la forma documentada (docs.datalastic.com y
api.myshiptracking.com/docs/vessels-in-zone, leídas el 01-12-2026).
"""

import asyncio
import json
import urllib.request
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

import pytest

from cfds_intel.chokepoints.__main__ import main
from cfds_intel.chokepoints.ais import AisPosition, Static, Tracker
from cfds_intel.chokepoints.config import ChokepointConfigError, ChokepointsConfig, load_config
from cfds_intel.chokepoints.rest import (
    CreditLedger,
    RestError,
    datalastic_ship_type,
    datalastic_zones,
    myshiptracking_zones,
    nav_status_of,
    parse_datalastic,
    parse_myshiptracking,
    poll_once,
)
from cfds_intel.chokepoints.service import serve_rest
from cfds_intel.chokepoints.status import Feed

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "chokepoints.toml").read_text()
CFG = load_config(TEXT)
T0 = datetime(2026, 12, 20, 12, 0, tzinfo=UTC)
KEY = "test-key-not-real-5678"
HORMUZ = CFG.by_id()["chokepoint6"]


def dl_vessel(
    mmsi: str = "538004629", t: str = "Tanker", age_min: int = 5, **kw: object
) -> dict[str, object]:
    v: dict[str, object] = {
        "uuid": "9922c8cb-961d-20ac-761a-05fd3641aeee",
        "name": "CHEM EXAMPLE",
        "mmsi": mmsi,
        "imo": "9587790",
        "type": t,
        "type_specific": "Oil or Chemical Tanker",
        "lat": HORMUZ.lat + 0.05,
        "lon": HORMUZ.lon,
        "speed": 11.5,
        "course": 120,
        "heading": 118,
        "navigation_status": "Under way using engine",
        "destination": "FUJAIRAH",
        "last_position_UTC": (T0 - timedelta(minutes=age_min)).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "eta_UTC": "2026-12-22T06:00:00Z",
        "distance": 3.1,
    }
    v.update(kw)
    return v


def dl_body(vessels: list[dict[str, object]]) -> bytes:
    return json.dumps(
        {
            "data": {
                "point": {"lat": 0, "lon": 0, "radius": 32},
                "total": len(vessels),
                "vessels": vessels,
            },
            "meta": {"endpoint": "/api/v0/vessel_inradius", "success": True},
        }
    ).encode()


def mst_vessel(
    mmsi: int = 538001111, vtype: int = 8, age_min: int = 5, **kw: object
) -> dict[str, object]:
    v: dict[str, object] = {
        "vessel_name": "EXAMPLE",
        "mmsi": mmsi,
        "imo": None,
        "vtype": vtype,
        "lat": HORMUZ.lat,
        "lng": HORMUZ.lon + 0.05,
        "course": 511,
        "speed": 9.0,
        "nav_status": 0,
        "received": (T0 - timedelta(minutes=age_min)).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    v.update(kw)
    return v


def mst_body(vessels: list[dict[str, object]]) -> bytes:
    return json.dumps(
        {"status": "success", "duration": "0.002", "timestamp": "x", "data": vessels}
    ).encode()


def test_tipo_de_datalastic_por_texto() -> None:
    assert datalastic_ship_type("Tanker") == 80
    assert datalastic_ship_type("Cargo - Hazard A (Major)") == 71
    assert datalastic_ship_type("Tanker: Hazardous category D") == 84
    assert datalastic_ship_type("Cargo") == 70
    assert datalastic_ship_type("Passenger") is None
    assert datalastic_ship_type(None) is None
    assert nav_status_of("At anchor") == 1
    assert nav_status_of(15) == 15
    assert nav_status_of("?") is None and nav_status_of(16) is None


def test_datalastic_normaliza_y_descarta_viejo_o_de_otro_tipo() -> None:
    body = dl_body(
        [
            dl_vessel(),
            dl_vessel("538000002", "Passenger"),
            dl_vessel("538000003", age_min=120),
            dl_vessel("x"),
        ]
    )
    out, charged = parse_datalastic(body, T0, 60)
    assert charged == 4  # se cobra cada buque devuelto
    assert len(out) == 1
    s = out[0]
    assert (s.mmsi, s.ship_type, s.imo, s.sog, s.cog, s.heading, s.nav_status) == (
        "538004629",
        80,
        9587790,
        11.5,
        120.0,
        118,
        0,
    )
    assert s.eta == datetime(2026, 12, 22, 6, 0, tzinfo=UTC)
    assert s.length is None and s.draught is None
    with pytest.raises(RestError):
        parse_datalastic(b'{"meta": {"success": false}}', T0, 60)
    with pytest.raises(RestError):
        parse_datalastic(b"<html>", T0, 60)


def test_myshiptracking_simple_y_extendido() -> None:
    out, charged = parse_myshiptracking(
        mst_body([mst_vessel(), mst_vessel(239011300, vtype=9), mst_vessel(538002, age_min=90)]),
        T0,
        60,
    )
    assert charged == 3 and len(out) == 1
    assert (out[0].ship_type, out[0].cog, out[0].heading, out[0].mmsi) == (
        80,
        511.0,
        None,
        "538001111",
    )
    ext = mst_vessel(
        ais_type=71,
        size_a=300,
        size_b=30,
        size_c=25,
        size_d=25,
        draught=12.5,
        destination="ROTTERDAM",
        eta="2026-12-30T10:00:00Z",
    )
    (s,), _ = parse_myshiptracking(mst_body([ext]), T0, 60)
    assert (s.ship_type, s.length, s.beam, s.draught, s.destination) == (
        71,
        330.0,
        50.0,
        12.5,
        "ROTTERDAM",
    )
    err = json.dumps({"status": "error", "code": "ERR_NO_CREDITS", "message": "x"}).encode()
    with pytest.raises(RestError, match="ERR_NO_CREDITS"):
        parse_myshiptracking(err, T0, 60)


def test_zonas_sin_clave_en_la_url() -> None:
    rc = CFG.ais.rest["datalastic"]
    dz = datalastic_zones(CFG, rc)
    assert len(dz) == len(CFG.chokepoints)
    assert "vessel_inradius?" in dz[0].url and "radius=32.4" in dz[0].url
    mz = myshiptracking_zones(CFG, CFG.ais.rest["myshiptracking"])
    assert len(mz) == len(CFG.chokepoints) and "response=simple" in mz[0].url
    lanes = replace(CFG.ais.rest["myshiptracking"], include_lanes=True)
    assert len(myshiptracking_zones(CFG, lanes)) == len(CFG.chokepoints) + len(CFG.ais.lanes)
    assert all(KEY not in z.url for z in dz + mz)


class Opener:
    def __init__(self, bodies: list[bytes]) -> None:
        self.bodies = bodies
        self.reqs: list[urllib.request.Request] = []

    def __call__(self, req: urllib.request.Request, timeout: int) -> bytes:
        self.reqs.append(req)
        if not self.bodies:
            raise OSError(f"sin red ({KEY})")
        return self.bodies.pop(0)


def with_cap(source: str, cap: int) -> ChokepointsConfig:
    rest = dict(CFG.ais.rest)
    rest[source] = replace(rest[source], max_credits_per_day=cap)
    return replace(CFG, ais=replace(CFG.ais, rest=rest))


def test_poll_pasa_al_tracker_y_anota_creditos(tmp_path: Path) -> None:
    n = len(CFG.chokepoints)
    op = Opener([dl_body([dl_vessel()])] + [dl_body([])] * (n - 1))
    tracker = Tracker(CFG, source="datalastic")
    ledger = CreditLedger.load(tmp_path / "c.json")
    rep = poll_once(CFG, "datalastic", KEY, op, tracker, ledger, T0, print)
    assert (rep.zones, rep.vessels, rep.credits, rep.kept) == (n, 1, 1, 1)
    assert op.reqs[0].get_header("X-api-key") == KEY and KEY not in op.reqs[0].full_url
    (p,) = tracker.drain()
    assert (p.source, p.chokepoint_id, p.available_at, p.ship_type) == (
        "datalastic",
        "chokepoint6",
        T0,
        80,
    )
    (st,) = tracker.drain_statics()
    assert st.source == "datalastic" and st.category.startswith("tanker")
    assert tracker.last_message_at == T0
    assert CreditLedger.load(tmp_path / "c.json").spent("datalastic", T0.date()) == 1


def test_tope_de_creditos_salta_zonas(tmp_path: Path) -> None:
    cfg = with_cap("myshiptracking", 3)
    many = mst_body([mst_vessel(538000000 + i) for i in range(3)])
    op = Opener([many] * 20)
    ledger = CreditLedger.load(tmp_path / "c.json")
    logs: list[str] = []
    rep = poll_once(cfg, "myshiptracking", KEY, op, Tracker(cfg), ledger, T0, logs.append)
    assert rep.zones == 1 and rep.skipped == len(CFG.chokepoints) - 1
    assert op.reqs[0].get_header("Authorization") == f"Bearer {KEY}"
    assert any("tope" in m for m in logs)
    # Al día siguiente vuelve a consultar; la estimación por zona evita pasarse del tope.
    ledger.used.clear()
    rep = poll_once(cfg, "myshiptracking", KEY, op, Tracker(cfg), ledger, T0, logs.append)
    assert rep.credits <= 3


def test_libreta_guarda_solo_7_dias(tmp_path: Path) -> None:
    led = CreditLedger.load(tmp_path / "x" / "c.json")
    for d in range(10):
        led.add("datalastic", date(2026, 12, 1 + d), 5)
    again = CreditLedger.load(tmp_path / "x" / "c.json")
    assert len(again.used) == 7 and again.spent("datalastic", date(2026, 12, 10)) == 5
    (tmp_path / "bad.json").write_text("no es json")
    assert CreditLedger.load(tmp_path / "bad.json").used == {}


class Sink:
    def __init__(self) -> None:
        self.saved: list[AisPosition] = []
        self.statics: list[Static] = []
        self.status_calls: list[tuple[Feed, str]] = []

    def save(self, rows: list[AisPosition], statics: list[Static], now: datetime) -> int:
        self.saved += rows
        self.statics += statics
        return len(rows)

    def status(self, now: datetime, feed: Feed, source: str = "aisstream") -> None:
        self.status_calls.append((feed, source))


def run_rest(op: Opener, primary: bool, ticks: int, tmp: Path) -> tuple[Sink, list[str]]:
    sink, logs = Sink(), list[str]()
    clock = iter(T0 + timedelta(minutes=10 * i) for i in range(100))

    async def nosleep(_: float) -> None:
        return None

    asyncio.run(
        serve_rest(
            CFG,
            "datalastic",
            KEY,
            op,
            sink,
            CreditLedger.load(tmp / "c.json"),
            lambda: next(clock),
            log=logs.append,
            sleep=nosleep,
            primary=primary,
            max_ticks=ticks,
        )
    )
    return sink, logs


def test_servicio_consulta_cada_poll_minutes_y_calcula_estado(tmp_path: Path) -> None:
    n = len(CFG.chokepoints)
    op = Opener([dl_body([dl_vessel()])] + [dl_body([])] * (3 * n))
    sink, _ = run_rest(op, primary=True, ticks=7, tmp=tmp_path)
    assert len(op.reqs) == 2 * n  # 7 vueltas de 10 min: consulta a los 0 y a los 60
    assert len(sink.saved) == 1 and sink.saved[0].source == "datalastic"
    assert len(sink.status_calls) == 7 and sink.status_calls[0][1] == "datalastic"


def test_servicio_secundario_no_calcula_estado_y_tapa_la_clave(tmp_path: Path) -> None:
    sink, logs = run_rest(Opener([]), primary=False, ticks=2, tmp=tmp_path)
    assert sink.status_calls == []
    assert any("falló" in m for m in logs) and all(KEY not in m for m in logs)


def test_config_fuente_valida() -> None:
    assert CFG.ais.source == "aisstream"
    assert CFG.ais.stale_minutes_of("datalastic") == 120
    assert CFG.ais.stale_minutes_of("aisstream") == CFG.ais.stale_minutes
    with pytest.raises(ChokepointConfigError):
        load_config(TEXT.replace('source = "aisstream"', 'source = "aishub"'))
    with pytest.raises(ChokepointConfigError):
        load_config(
            TEXT.replace(
                'base_url = "https://api.datalastic.com/api/v0/"', 'base_url = "http://x/"'
            )
        )
    with pytest.raises(ChokepointConfigError):
        load_config(TEXT.replace("include_lanes = false", "include_lanes = 1", 1))


ENV = {"CFDS_DATA_MACHINE": "1"}


@pytest.mark.parametrize(
    ("args", "expected"),
    [
        (["ais", "--source", "datalastic"], "falta DATALASTIC_API_KEY"),
        (["ais", "--serve", "--source", "myshiptracking"], "falta MYSHIPTRACKING_API_KEY"),
        (["ais", "--source", "none"], "la fuente es none"),
    ],
)
def test_main_fuentes_apagadas(
    args: list[str], expected: str, capsys: pytest.CaptureFixture[str]
) -> None:
    def no_net(*_: object) -> bytes:
        raise AssertionError("no tenía que consultar")

    assert main(["x", *args], env=ENV, opener=no_net) == 0
    assert expected in capsys.readouterr().out


@pytest.mark.parametrize("args", [["ais", "--source"], ["ais", "--source", "aishub"]])
def test_main_fuente_mal_escrita(args: list[str]) -> None:
    assert main(["x", *args], env=ENV) == 2


def test_main_vuelta_de_prueba_sin_guardar(
    capsys: pytest.CaptureFixture[str], tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("HOME", str(tmp_path))
    n = len(CFG.chokepoints)
    op = Opener([dl_body([dl_vessel(age_min=0)])] + [dl_body([])] * (n - 1))
    env = ENV | {"DATALASTIC_API_KEY": KEY}
    assert main(["x", "ais", "--source", "datalastic"], env=env, opener=op) == 0
    out = capsys.readouterr().out
    assert "no se guardó nada" in out and "1 buques cobrados" in out
    assert (tmp_path / ".cache" / "cfds" / "ais_credits.json").exists()
    rc = main(["x", "ais", "--source", "datalastic"], env=env, opener=Opener([]))
    err = capsys.readouterr().err
    assert rc == 1 and KEY not in err
