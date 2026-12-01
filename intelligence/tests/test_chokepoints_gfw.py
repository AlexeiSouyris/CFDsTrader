"""Presencia diaria de Global Fishing Watch (ADR 0025 §1, #1106). Sin red.

Los reportes son inventados con la forma de la documentación de 4Wings (ejemplo 10 de report,
leído el 01-12-2026): {"entries": [{"public-global-presence:v3.0": [{date, vessel_type, hours,
lat, lon, vesselIDs}]}]}.
"""

import json
import os
import urllib.parse
import urllib.request
import uuid
from dataclasses import asdict, replace
from datetime import UTC, date, datetime, timedelta
from pathlib import Path

import psycopg
import pytest
from jsonschema import Draft202012Validator

from cfds_intel.chokepoints import gfw
from cfds_intel.chokepoints.__main__ import main
from cfds_intel.chokepoints.config import ChokepointConfigError, Lane, load_config

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "chokepoints.toml").read_text()
CFG = load_config(TEXT)
NOW = datetime(2026, 12, 20, 6, 0, tzinfo=UTC)
KEY = "gfw-test-key-not-real-9999"
DS = "public-global-presence:v3.0"
ZONE = gfw.zones(CFG)[0]


def row(day: str = "2026-12-15", t: str = "cargo", h: float = 24.5, n: int = 3, **kw: object):  # type: ignore[no-untyped-def]
    r: dict[str, object] = {
        "date": day,
        "vessel_type": t,
        "hours": h,
        "lat": 26.5,
        "lon": 56.4,
        "vesselIDs": n,
    }
    r.update(kw)
    return r


def report(rows: list[dict[str, object]]) -> bytes:
    return json.dumps(
        {
            "total": 1,
            "limit": None,
            "offset": None,
            "nextOffset": None,
            "metadata": {},
            "entries": [{DS: rows}],
        }
    ).encode()


def test_url_y_pedido_con_la_clave_solo_en_el_encabezado() -> None:
    url = gfw.report_url(CFG, date(2026, 12, 10), date(2026, 12, 20))
    q = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(url).query))
    assert url.startswith("https://gateway.api.globalfishingwatch.org/v3/4wings/report?")
    assert q == {
        "spatial-resolution": "LOW",
        "temporal-resolution": "DAILY",
        "group-by": "GEARTYPE",
        "datasets[0]": "public-global-presence:latest",
        "filters[0]": "vessel_type in ('cargo')",
        "date-range": "2026-12-10,2026-12-20",
        "format": "JSON",
    }
    req = gfw.request(CFG, KEY, url, ZONE)
    assert req.get_method() == "POST" and KEY not in req.full_url
    assert req.get_header("Authorization") == f"Bearer {KEY}"
    body = json.loads(req.data)  # type: ignore[arg-type]
    ring = body["geojson"]["coordinates"][0]
    assert body["geojson"]["type"] == "Polygon" and ring[0] == ring[-1] and len(ring) == 5


def test_zonas_pasos_y_rutas() -> None:
    assert [z.zone_id for z in gfw.zones(CFG)] == [c.id for c in CFG.chokepoints]
    lanes = replace(CFG, gfw=replace(CFG.gfw, include_lanes=True))
    assert len(gfw.zones(lanes)) == len(CFG.chokepoints) + len(CFG.ais.lanes)


def test_parse_suma_tipos_pedidos_y_valida_contrato() -> None:
    body = report(
        [row(), row(h=1.5, n=1, vessel_type="carrier"), row(day="2026-12-16"), row(h=0.5, n=1)]
    )
    cells = gfw.parse_report(CFG, body, ZONE, NOW)
    assert len(cells) == 2
    c = cells[0]
    assert (c.date, c.hours, c.vessels, c.dataset, c.vessel_types) == (
        date(2026, 12, 15),
        25.0,
        4,
        DS,
        "cargo",
    )
    schema = json.loads((ROOT / "contracts" / "chokepoint_presence_day.v1.schema.json").read_text())
    doc = asdict(c) | {"date": "2026-12-15", "available_at": "2026-12-20T06:00:00Z"}
    Draft202012Validator(schema).validate(doc)


@pytest.mark.parametrize(
    "body",
    [
        b"no es json",
        json.dumps({"statusCode": 429, "messages": [{"title": "Too Many Requests"}]}).encode(),
        report([row(day="2026-12-20")]),  # el día todavía no terminó
        report([row(day="ayer")]),
        report([row(hours=-1)]),
        report([row(vesselIDs=1.5)]),
        report([row(lat=95)]),
        json.dumps({"entries": [{DS: [row()], "otro:v1": [row()]}]}).encode(),
    ],
)
def test_respuesta_rara_falla_la_zona(body: bytes) -> None:
    with pytest.raises(gfw.GfwError):
        gfw.parse_report(CFG, body, ZONE, NOW)


def test_plan_guarda_solo_dias_nuevos_o_cambiados() -> None:
    cells = gfw.parse_report(CFG, report([row(), row(day="2026-12-16")]), ZONE, NOW)
    todo, changed, same = gfw.plan(cells, {})
    assert (len(todo), changed, same) == (2, 2, 0)
    latest = {(ZONE.zone_id, date(2026, 12, 15)): gfw.fingerprint(cells[:1])}
    todo, changed, same = gfw.plan(cells, latest)
    assert (len(todo), changed, same) == (1, 1, 1) and todo[0].date == date(2026, 12, 16)


def test_config_gfw_invalida() -> None:
    assert CFG.gfw.vessel_types == ("cargo",)
    for bad in [
        ('vessel_types = ["cargo"]', 'vessel_types = ["tanker"]'),
        ('vessel_types = ["cargo"]', "vessel_types = []"),
        ('spatial_resolution = "LOW"', 'spatial_resolution = "MEDIUM"'),
        ("retention_days = 400", "retention_days = 7"),
        ('report_url = "https://gateway', 'report_url = "http://gateway'),
    ]:
        with pytest.raises(ChokepointConfigError):
            load_config(TEXT.replace(*bad))


def test_main_sin_clave_apagado(capsys: pytest.CaptureFixture[str]) -> None:
    def no_db() -> psycopg.Connection:
        raise AssertionError("no tenía que conectarse")

    assert main(["x", "gfw"], env={"CFDS_DATA_MACHINE": "1"}, connect=no_db) == 0
    assert "GFW sin clave: apagado" in capsys.readouterr().out
    assert main(["x", "gfw"], env={"GFW_API_KEY": KEY}) == 2  # fuera de la máquina de datos


class Opener:
    def __init__(self, bodies: list[bytes | Exception]) -> None:
        self.bodies = bodies
        self.reqs: list[urllib.request.Request] = []

    def __call__(self, req: urllib.request.Request, timeout: int) -> bytes:
        self.reqs.append(req)
        b = self.bodies.pop(0) if self.bodies else report([])
        if isinstance(b, Exception):
            raise b
        return b


@pytest.mark.pg
def test_corrida_guarda_versiones_y_borra_por_retencion() -> None:
    conn = psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)
    now = datetime.now(UTC).replace(microsecond=0)
    day = (now - timedelta(days=4)).date().isoformat()
    # Dos rutas propias de esta corrida (la tabla no deja borrar lo de corridas anteriores).
    ids = [f"t{uuid.uuid4().hex[:12]}", f"t{uuid.uuid4().hex[:12]}"]
    lanes = tuple(Lane(i, "prueba", 26.0, 56.0, 27.0, 57.0) for i in ids)
    cfg = replace(
        CFG,
        chokepoints=(),
        ais=replace(CFG.ais, lanes=lanes),
        gfw=replace(CFG.gfw, include_lanes=True),
    )
    zone = gfw.zones(cfg)[0]
    logs: list[str] = []
    first = Opener([report([row(day=day, h=10.0)]), OSError(f"429 {KEY}")])
    rep = gfw.run(cfg, KEY, first, conn, lambda: now, logs.append, sleep=lambda _: None)
    assert (rep.zones, rep.failed, rep.saved) == (1, 1, 1)
    assert all(KEY not in m for m in logs) and len(first.reqs) == 2
    # Igual al día siguiente: no se repite; con una celda más, versión nueva del día entero.
    later = now + timedelta(hours=1)
    same = gfw.run(
        cfg,
        KEY,
        Opener([report([row(day=day, h=10.0)])]),
        conn,
        lambda: later,
        logs.append,
        sleep=lambda _: None,
    )
    assert same.saved == 0 and same.same_days == 1
    more = report([row(day=day, h=10.0), row(day=day, lat=26.6, h=2.0)])
    later2 = later + timedelta(hours=1)
    rev = gfw.run(cfg, KEY, Opener([more]), conn, lambda: later2, logs.append, sleep=lambda _: None)
    assert rev.saved == 2
    n = conn.execute(
        "SELECT count(DISTINCT available_at) FROM chokepoint_presence_days "
        "WHERE zone_id = %s AND date = %s",
        (zone.zone_id, day),
    ).fetchone()
    assert n is not None and n[0] >= 2
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM chokepoint_presence_days WHERE date = %s", (day,))
    with pytest.raises(psycopg.errors.CheckViolation):
        gfw.insert_cells(
            conn,
            [
                replace(
                    gfw.parse_report(cfg, report([row(day=day)]), zone, now)[0],
                    available_at=now - timedelta(days=9),
                )
            ],
        )
