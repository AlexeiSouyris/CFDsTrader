"""Grados-día de NOAA CPC (ADR 0027, #1128). Sin red: archivos inventados con el formato leído el
01-12-2026 (cabecera de tres líneas, `Region|AAAAMMDD|...`, una fila por región)."""

import json
import os
import urllib.request
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from decimal import Decimal
from pathlib import Path

import psycopg
import pytest
from jsonschema import Draft202012Validator

from cfds_intel.degree_days import cpc
from cfds_intel.degree_days.__main__ import main

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "degree_days.toml").read_text()
CFG = cpc.load_config(TEXT)
SRC = CFG.source
SCHEMA = json.loads((ROOT / "contracts" / "degree_day.v1.schema.json").read_text())
REGIONS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "CONUS"]


def table(kind: str, cols: list[str], value: str = "10", rows: list[str] | None = None) -> str:
    product = cpc.PRODUCTS[kind]
    lines = [
        f"Product: {product}",
        "Regions: CPC::Regions::CensusDivisions",
        "Weights: Population",
        "Region|" + "|".join(cols),
    ]
    for r in rows if rows is not None else REGIONS:
        lines.append(r + "|" + "|".join(value for _ in cols))
    return "\n".join(lines) + "\n"


def mmdd() -> list[str]:
    d, out = date(2024, 1, 1), []
    while d.year == 2024:
        out.append(d.strftime("%m%d"))
        d += timedelta(days=1)
    return out


def days(start: date, n: int) -> list[str]:
    return [(start + timedelta(days=i)).strftime("%Y%m%d") for i in range(n)]


def test_config_del_repo_prendida_y_validaciones() -> None:
    assert CFG.source.enabled is True  # ADR 0027 aprobado el 02-12-2026
    assert CFG.source.regions[0] == "CONUS" and CFG.source.normals == "1981-2010"
    for bad in (
        TEXT.replace("enabled = true", "enabled = 1"),
        TEXT.replace("https://ftp.cpc.ncep.noaa.gov", "http://ftp.cpc.ncep.noaa.gov"),
        TEXT.replace('weights = "Population"', 'weights = "Area"'),
        TEXT.replace('"CONUS", "1"', '"CONUS", "CONUS"'),
        TEXT.replace("days_back = 45", "days_back = 0"),
    ):
        with pytest.raises(cpc.DegreeDaysError):
            cpc.load_config(bad)
    assert cpc.year_url(SRC, 2026, "hdd").endswith("/2026/Population.Heating.txt")
    assert cpc.normals_url(SRC, "cdd").endswith("/climatology/1981-2010/Population.Cooling.txt")


def test_apagada_no_abre_ninguna_conexion(capsys: pytest.CaptureFixture[str]) -> None:
    def no_db() -> psycopg.Connection:
        raise AssertionError("no tenía que conectarse")

    def no_net(req: urllib.request.Request, timeout: int) -> bytes:
        raise AssertionError("no tenía que pedir nada")

    off = TEXT.replace("enabled = true", "enabled = false")
    assert main([], {"CFDS_DATA_MACHINE": "1"}, connect=no_db, opener=no_net, config_text=off) == 0
    assert "apagado" in capsys.readouterr().out
    assert main(["--x"], {}) == 2
    on = TEXT
    assert (
        main([], {}, connect=no_db, opener=no_net, config_text=on) == 2
    )  # no es la máquina de datos


def test_normales_y_anio_validan_contrato() -> None:
    normals = cpc.parse_normals(table("hdd", mmdd(), "20"), "hdd", SRC.regions)
    assert normals[("CONUS", "0229")] == Decimal(20)
    now = datetime(2026, 1, 4, 9, 0, tzinfo=UTC)
    rows = cpc.parse_year(
        table("hdd", days(date(2026, 1, 1), 3), "31"), "hdd", 2026, SRC, normals, now
    )
    assert len(rows) == 3 * len(SRC.regions)
    v = Draft202012Validator(SCHEMA)
    for r in rows:
        v.validate(r.to_contract())
    assert rows[0].to_contract()["available_at"] == "2026-01-04T09:00:00Z"


@pytest.mark.parametrize(
    "body",
    [
        "<html>error</html>",
        table("cdd", days(date(2026, 1, 1), 2)),  # producto de refrigeración en el de calefacción
        table("hdd", days(date(2026, 1, 1), 2), rows=["1", "2"]),  # faltan regiones
        table("hdd", days(date(2026, 1, 1), 2), value="-9999"),
        table("hdd", days(date(2026, 1, 1), 2), value="x"),
        table("hdd", days(date(2026, 1, 1), 2), rows=[*REGIONS, "CONUS"]),
        table("hdd", ["20260101", "20260101"]),
        table("hdd", days(date(2025, 12, 31), 2)),  # columna de otro año
        table("hdd", days(date(2026, 1, 3), 1)),  # el 3 todavía no terminó en el Pacífico
    ],
)
def test_archivo_raro_falla_entero(body: str) -> None:
    normals = cpc.parse_normals(table("hdd", mmdd()), "hdd", SRC.regions)
    now = datetime(2026, 1, 4, 7, 59, tzinfo=UTC)
    with pytest.raises(cpc.DegreeDaysError):
        cpc.parse_year(body, "hdd", 2026, SRC, normals, now)


def test_normales_incompletas_fallan() -> None:
    with pytest.raises(cpc.DegreeDaysError):
        cpc.parse_normals(table("hdd", mmdd()[:365]), "hdd", SRC.regions)


def test_plan_solo_nuevos_o_cambiados() -> None:
    at = datetime(2026, 1, 10, tzinfo=UTC)
    r = cpc.DegreeDay("CONUS", "hdd", date(2026, 1, 2), Decimal(30), Decimal(28), "1981-2010", at)
    old = replace(r, date=date(2025, 12, 1))
    latest = {("CONUS", "hdd", date(2026, 1, 2)): Decimal(30)}
    assert cpc.plan([r, old], latest, date(2026, 1, 1)) == ([], 1)
    changed = replace(r, value=Decimal(31))
    assert cpc.plan([changed], latest, date(2026, 1, 1)) == ([changed], 0)


class Opener:
    def __init__(self, year_value: str, now: datetime) -> None:
        self.value = year_value
        self.now = now
        self.urls: list[str] = []

    def __call__(self, req: urllib.request.Request, timeout: int) -> bytes:
        self.urls.append(req.full_url)
        kind = "hdd" if "Heating" in req.full_url else "cdd"
        if "climatology" in req.full_url:
            return table(kind, mmdd(), "15").encode()
        year = int(req.full_url.rsplit("/", 2)[1])
        last = min(date(year, 12, 31), self.now.date() - timedelta(days=2))
        start = date(year, 1, 1)
        return table(kind, days(start, (last - start).days + 1), self.value).encode()


@pytest.mark.pg
def test_corrida_guarda_y_versiona() -> None:
    conn = psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)
    now = datetime.now(UTC).replace(microsecond=0)
    cfg = replace(CFG, source=replace(SRC, regions=("CONUS",)), days_back=3)
    first = Opener("12", now)
    rep = cpc.run(cfg, first, conn, lambda: now, backfill=False, sleep=lambda _: None)
    assert rep.files >= 4 and rep.saved >= 1
    assert all(u.startswith(SRC.base_url) for u in first.urls)
    later = now + timedelta(seconds=1)
    same = cpc.run(
        cfg, Opener("12", now), conn, lambda: later, backfill=False, sleep=lambda _: None
    )
    assert same.saved == 0 and same.same >= 1
    later2 = now + timedelta(seconds=2)
    rev = cpc.run(
        cfg, Opener("13", now), conn, lambda: later2, backfill=False, sleep=lambda _: None
    )
    assert rev.saved == rep.saved
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM degree_days WHERE available_at = %s", (later2,))
    today = now.date()
    with pytest.raises(psycopg.errors.CheckViolation):
        cpc.insert_rows(
            conn,
            [cpc.DegreeDay("CONUS", "hdd", today, Decimal(1), Decimal(1), "1981-2010", now)],
        )
