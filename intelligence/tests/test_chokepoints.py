"""Pasos estrechos: config, lectura de IMF PortWatch y revisiones (ADR 0022, #996). Sin red."""

import json
import urllib.parse
import urllib.request
from datetime import UTC, date, datetime
from pathlib import Path

import pytest

from cfds_intel.chokepoints.__main__ import main
from cfds_intel.chokepoints.config import ChokepointConfigError, load_config
from cfds_intel.chokepoints.portwatch import (
    PortWatchError,
    TransitDay,
    fetch_days,
    parse_page,
    query_url,
)
from cfds_intel.chokepoints.store import plan_rows

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "chokepoints.toml").read_text())
T0 = datetime(2026, 11, 30, 15, 0, tzinfo=UTC)


def attrs(**kw: object) -> dict[str, object]:
    base: dict[str, object] = {
        "portid": "chokepoint6",
        "portname": "Strait of Hormuz",
        "year": 2026,
        "month": 11,
        "day": 20,
        "n_tanker": 41,
        "n_total": 102,
        "capacity_tanker": 3_210_000,
    }
    base.update(kw)
    return base


def page(rows: list[dict[str, object]], more: bool = False) -> bytes:
    doc: dict[str, object] = {"features": [{"attributes": a} for a in rows]}
    if more:
        doc["exceededTransferLimit"] = True
    return json.dumps(doc).encode()


def test_config_real_es_valida() -> None:
    ids = [c.id for c in CFG.chokepoints]
    assert "chokepoint6" in ids and len(ids) == len(set(ids))
    assert CFG.by_id()["chokepoint6"].countries == ("IR", "MU", "AE")
    assert CFG.portwatch.service_url.startswith("https://")


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('id = "chokepoint6"', 'id = "hormuz"'),
        ('countries = ["IR", "MU", "AE"]', 'countries = ["IRN"]'),
        ("quad_classes = [4]", "quad_classes = [1]"),
        ("page_size = 2000", "page_size = 0"),
        ("lat = 26.6", "lat = 99.0"),
        ('service_url = "https://', 'service_url = "http://'),
    ],
)
def test_config_invalida_falla(old: str, new: str) -> None:
    text = (ROOT / "config" / "chokepoints.toml").read_text()
    assert old in text
    with pytest.raises(ChokepointConfigError):
        load_config(text.replace(old, new, 1))


def test_config_id_repetido_falla() -> None:
    text = (ROOT / "config" / "chokepoints.toml").read_text()
    with pytest.raises(ChokepointConfigError):
        load_config(text.replace('id = "chokepoint4"', 'id = "chokepoint6"'))


def test_query_url_pide_solo_los_pasos_de_la_config() -> None:
    url = query_url(CFG, 2026, 4000)
    q = urllib.parse.parse_qs(urllib.parse.urlsplit(url).query)
    assert url.startswith(CFG.portwatch.service_url + "/query?")
    assert "'chokepoint6'" in q["where"][0] and "year >= 2026" in q["where"][0]
    assert q["resultOffset"] == ["4000"] and q["orderByFields"] == ["ObjectId"]
    assert q["f"] == ["json"] and q["returnGeometry"] == ["false"]


def test_parse_page_lee_la_fila() -> None:
    rows, more = parse_page(CFG, page([attrs()]), T0)
    assert not more
    assert rows == [
        TransitDay(
            "chokepoint6",
            "Strait of Hormuz",
            date(2026, 11, 20),
            41,
            102,
            3_210_000,
            T0,
            CFG.portwatch.service_url,
        )
    ]


@pytest.mark.parametrize(
    "bad",
    [
        attrs(portid="chokepoint99"),
        attrs(portname="Hormuz"),
        attrs(n_tanker=-1),
        attrs(n_tanker=None),
        attrs(n_tanker=4.5),
        attrs(capacity_tanker=True),
        attrs(month=13),
        attrs(day=31, month=11),
    ],
)
def test_parse_page_fila_rara_falla(bad: dict[str, object]) -> None:
    with pytest.raises(PortWatchError):
        parse_page(CFG, page([attrs(), bad]), T0)


@pytest.mark.parametrize(
    "body",
    [
        b'{"error":{"code":400,"message":"Invalid URL","details":["Invalid URL"]}}',
        b"Bad Request",
        b"[]",
        b"{}",
        b'{"features": [], "exceededTransferLimit": true}',
    ],
)
def test_parse_page_respuesta_rara_falla(body: bytes) -> None:
    with pytest.raises(PortWatchError):
        parse_page(CFG, body, T0)


def test_fetch_days_pagina_y_usa_la_hora_del_final() -> None:
    bodies = [page([attrs(day=1), attrs(day=2)], more=True), page([attrs(day=3)])]
    seen: list[str] = []

    def opener(req: urllib.request.Request, timeout: int) -> bytes:
        seen.append(req.full_url)
        assert req.get_header("User-agent") == CFG.portwatch.user_agent
        return bodies[len(seen) - 1]

    clock = iter([T0, datetime(2026, 11, 30, 15, 2, tzinfo=UTC)])
    sleeps: list[float] = []
    rows = fetch_days(CFG, 2026, opener, now=lambda: next(clock), sleep=sleeps.append)
    assert [r.date.day for r in rows] == [1, 2, 3]
    assert {r.available_at for r in rows} == {datetime(2026, 11, 30, 15, 2, tzinfo=UTC)}
    assert "resultOffset=0" in seen[0] and "resultOffset=2" in seen[1]
    assert sleeps == [CFG.portwatch.min_interval_secs]


def test_fetch_days_corta_si_no_termina() -> None:
    with pytest.raises(PortWatchError):
        fetch_days(
            CFG, 2026, lambda req, t: page([attrs()], more=True), sleep=lambda s: None, max_pages=3
        )


def day(d: int, n: int = 41) -> TransitDay:
    return TransitDay(
        "chokepoint6", "Strait of Hormuz", date(2026, 11, d), n, 102, 3_210_000, T0, "https://x"
    )


def test_plan_rows_nuevos_revisiones_e_iguales() -> None:
    latest = {
        ("chokepoint6", date(2026, 11, 1)): (41, 102, 3_210_000),
        ("chokepoint6", date(2026, 11, 2)): (40, 102, 3_210_000),
    }
    plan, rep = plan_rows([day(1), day(2), day(3)], latest)
    assert [r.date.day for r in plan] == [2, 3]
    assert (rep.new_days, rep.revisions, rep.unchanged) == (1, 1, 1)


def test_plan_rows_dia_repetido_gana_el_ultimo() -> None:
    plan, rep = plan_rows([day(5, 10), day(5, 11)], {})
    assert [r.n_tanker for r in plan] == [11] and rep.new_days == 1


def test_main_sin_maquina_de_datos_no_corre(capsys: pytest.CaptureFixture[str]) -> None:
    def no_connect() -> object:
        raise AssertionError("no tenía que conectarse")

    assert main(["x", "portwatch"], env={}, connect=no_connect) == 2  # type: ignore[arg-type]
    assert "CFDS_DATA_MACHINE" in capsys.readouterr().err


@pytest.mark.parametrize(
    "argv", [["x"], ["x", "otra"], ["x", "portwatch", "--todo"], ["x", "conflict", "--backfill"]]
)
def test_main_uso(argv: list[str]) -> None:
    assert main(argv, env={"CFDS_DATA_MACHINE": "1"}) == 2


def test_main_error_de_portwatch_sale_1(capsys: pytest.CaptureFixture[str]) -> None:
    class Conn:
        def __enter__(self) -> "Conn":
            return self

        def __exit__(self, *a: object) -> None:
            return None

    def opener(req: urllib.request.Request, timeout: int) -> bytes:
        return b'{"error":{"code":400,"message":"Invalid URL"}}'

    rc = main(
        ["x", "portwatch"],
        env={"CFDS_DATA_MACHINE": "1"},
        connect=lambda: Conn(),  # type: ignore[arg-type,return-value]
        opener=opener,
    )
    assert rc == 1 and "Invalid URL" in capsys.readouterr().err


def test_main_conflict_error_de_base_sale_1(capsys: pytest.CaptureFixture[str]) -> None:
    import psycopg

    class Conn:
        def __enter__(self) -> "Conn":
            return self

        def __exit__(self, *a: object) -> None:
            return None

        def execute(self, *a: object) -> object:
            raise psycopg.OperationalError("sin base")

    rc = main(
        ["x", "conflict"],
        env={"CFDS_DATA_MACHINE": "1"},
        connect=lambda: Conn(),  # type: ignore[arg-type,return-value]
    )
    assert rc == 1 and "sin base" in capsys.readouterr().err
