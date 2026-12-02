"""Mercados de predicción (ADR 0028, #1129). Sin red: respuestas inventadas con la forma de las
reales de Kalshi y de la Gamma API de Polymarket leídas el 01-12-2026."""

import json
import os
import urllib.parse
import urllib.request
import uuid
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from decimal import Decimal
from pathlib import Path

import psycopg
import pytest
from jsonschema import Draft202012Validator

from cfds_intel.prediction_markets import quotes as pm
from cfds_intel.prediction_markets.__main__ import main
from cfds_intel.prediction_markets.config import PredictionMarketsError, load_config

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "prediction_markets.toml").read_text()
CFG = load_config(TEXT)
SCHEMA = json.loads((ROOT / "contracts" / "prediction_market_quote.v1.schema.json").read_text())
NOW = datetime(2026, 12, 1, 18, 0, tzinfo=UTC)


def k_market(ticker: str = "KXFED-26DEC-T4.25", **kw: object) -> dict[str, object]:
    m: dict[str, object] = {
        "ticker": ticker,
        "event_ticker": "KXFED-26DEC",
        "title": "Will the upper bound of the federal funds rate be above 4.25%?",
        "yes_sub_title": "Above 4.25%",
        "strike_type": "greater",
        "floor_strike": 4.25,
        "close_time": "2026-12-09T18:55:00Z",
        "yes_bid_dollars": "0.4100",
        "yes_ask_dollars": "0.4300",
        "last_price_dollars": "0.4200",
        "volume_fp": "1200.00",
        "open_interest_fp": "800.00",
        "updated_time": "2026-12-01T17:30:00.123456Z",
    }
    m.update(kw)
    return m


def parsed(doc: object) -> dict[str, object]:
    """Como lo lee `_doc`: números con decimales como `Decimal`."""
    out: dict[str, object] = json.loads(json.dumps(doc), parse_float=Decimal)
    return out


def k_events() -> dict[str, object]:
    return {
        "events": [
            {"event_ticker": "KXFED-26DEC", "title": "Fed funds rate after Dec 2026 meeting?"}
        ],
        "cursor": "",
    }


def p_market(mid: str = "703257", **kw: object) -> dict[str, object]:
    m: dict[str, object] = {
        "id": mid,
        "question": "Fed decreases interest rates by 25 bps after December 2026 meeting?",
        "groupItemTitle": "25 bps decrease",
        "outcomes": '["Yes", "No"]',
        "outcomePrices": '["0.0295", "0.9705"]',
        "bestBid": 0.023,
        "bestAsk": 0.036,
        "lastTradePrice": 0.038,
        "volumeNum": 15234.5,
        "endDate": "2026-12-10T04:59:00Z",
        "closed": False,
        "updatedAt": "2026-12-01T17:00:00.5Z",
    }
    m.update(kw)
    return m


def p_events(markets: list[dict[str, object]], cursor: str | None = None) -> dict[str, object]:
    return {
        "events": [
            {
                "id": "770450",
                "slug": "fed-decision-in-december",
                "title": "Fed decision in December",
                "markets": markets,
            }
        ],
        "next_cursor": cursor,
    }


def test_config_del_repo_apagada_y_validaciones() -> None:
    assert CFG.kalshi.enabled and CFG.polymarket.enabled  # ADR 0028 aprobado el 02-12-2026
    assert CFG.kalshi.tags == ("KXFED",) and CFG.polymarket.tags == ("fed-rates", "geopolitics")
    for bad in (
        TEXT.replace("retention_days = 400", "retention_days = 7"),
        TEXT.replace("https://external-api.kalshi.com", "http://example.com"),
        TEXT.replace('series = ["KXFED"]', 'series = ["KX FED"]'),
        TEXT.replace("page_limit = 200", "page_limit = 5000"),
        TEXT.replace("max_bad_markets = 20", "max_bad_markets = -1"),
    ):
        with pytest.raises(PredictionMarketsError):
            load_config(bad)


def test_apagado_no_abre_ninguna_conexion(capsys: pytest.CaptureFixture[str]) -> None:
    def no_db() -> psycopg.Connection:
        raise AssertionError("no tenía que conectarse")

    def no_net(req: urllib.request.Request, timeout: int) -> bytes:
        raise AssertionError("no tenía que pedir nada")

    off = TEXT.replace("enabled = true", "enabled = false")
    assert main([], {"CFDS_DATA_MACHINE": "1"}, connect=no_db, opener=no_net, config_text=off) == 0
    assert "apagado" in capsys.readouterr().out
    on = TEXT
    assert main([], {}, connect=no_db, opener=no_net, config_text=on) == 2


def test_kalshi_valida_contrato_y_decimales() -> None:
    qs = pm.kalshi_quotes(
        parsed({"markets": [k_market()]}), "KXFED", pm.kalshi_events(k_events()), NOW
    )
    (q,) = qs
    assert q.yes_bid == Decimal("0.4100") and q.floor_strike == Decimal("4.25")
    assert q.event_title.startswith("Fed funds rate")
    Draft202012Validator(SCHEMA).validate(q.to_contract())


def test_polymarket_solo_binarios_abiertos_y_contrato() -> None:
    doc = json.loads(
        json.dumps(
            p_events(
                [
                    p_market(),
                    p_market("2", closed=True),
                    p_market("3", outcomes='["Up", "Down"]'),
                    p_market("4", lastTradePrice=None),
                ]
            )
        ),
        parse_float=Decimal,
    )
    qs = pm.polymarket_quotes(doc, "fed-rates", NOW)
    assert [q.market_id for q in qs] == ["703257", "4"]
    assert qs[0].last_price == Decimal("0.038") and qs[1].last_price == Decimal("0.0295")
    v = Draft202012Validator(SCHEMA)
    for q in qs:
        v.validate(q.to_contract())


@pytest.mark.parametrize(
    "market",
    [
        k_market(yes_bid_dollars="1.20"),
        k_market(yes_ask_dollars="-0.1"),
        k_market(ticker=""),
        k_market(volume_fp="-3"),
        k_market(close_time="2026-12-09"),
        k_market(last_price_dollars=True),
    ],
)
def test_kalshi_raro_falla(market: dict[str, object]) -> None:
    with pytest.raises(PredictionMarketsError):
        pm.kalshi_quotes(parsed({"markets": [market]}), "KXFED", {}, NOW)


def test_polymarket_raro_falla() -> None:
    for bad in (
        p_events([p_market(outcomePrices='["0.5"]')]),
        p_events([p_market(bestBid=2)]),
        p_events([p_market(outcomes="no es json")]),
        {"events": "x"},
    ):
        with pytest.raises(PredictionMarketsError):
            pm.polymarket_quotes(bad, "fed-rates", NOW)


@pytest.mark.parametrize(
    ("outcomes", "prices"),
    [
        ('["Yes", "No"]', '["0.0295", "0.9705"]'),  # forma documentada: texto con JSON
        (["Yes", "No"], ["0.0295", "0.9705"]),  # lista
    ],
)
def test_polymarket_acepta_lista_y_texto_json(outcomes: object, prices: object) -> None:
    doc = parsed(p_events([p_market(outcomes=outcomes, outcomePrices=prices, lastTradePrice=None)]))
    (q,) = pm.polymarket_quotes(doc, "fed-rates", NOW)
    assert q.last_price == Decimal("0.0295") and isinstance(q.last_price, Decimal)
    Draft202012Validator(SCHEMA).validate(q.to_contract())


def test_polymarket_saltea_inactivos_y_mal_formados() -> None:
    # Como el 1090488 real del 02-12-2026: inactivo, outcomePrices y clobTokenIds en null.
    inactive = p_market("1090488", active=False, outcomePrices=None, clobTokenIds=None)
    broken = p_market("5", outcomePrices=None)  # activo pero sin precios: mal formado
    out_of_range = p_market("6", bestBid=2)
    doc = parsed(p_events([inactive, broken, p_market(), out_of_range]))
    bad: list[str] = []
    qs = pm.polymarket_quotes(doc, "fed-rates", NOW, bad)
    assert [q.market_id for q in qs] == ["703257"]
    assert len(bad) == 2 and "5 outcomePrices" in bad[0] and "6 bestBid" in bad[1]
    with pytest.raises(PredictionMarketsError):  # sin `bad`, estricto
        pm.polymarket_quotes(doc, "fed-rates", NOW)


def test_kalshi_saltea_mal_formados() -> None:
    bad: list[str] = []
    doc = parsed({"markets": [k_market(yes_bid_dollars="1.20"), k_market("OK")]})
    qs = pm.kalshi_quotes(doc, "KXFED", {}, NOW, bad)
    assert [q.market_id for q in qs] == ["OK"] and len(bad) == 1


class Opener:
    """Responde según la ruta; anota los pedidos."""

    def __init__(self, fail_polymarket: bool = False, bad_polymarket: int = 0) -> None:
        self.urls: list[str] = []
        self.fail = fail_polymarket
        self.bad = bad_polymarket

    def __call__(self, req: urllib.request.Request, timeout: int) -> bytes:
        self.urls.append(req.full_url)
        u = urllib.parse.urlsplit(req.full_url)
        q = urllib.parse.parse_qs(u.query)
        if u.path.endswith("/events") and "kalshi" in u.netloc:
            return json.dumps(k_events()).encode()
        if u.path.endswith("/markets"):
            if "cursor" in q:
                return json.dumps(
                    {"markets": [k_market("KXFED-26DEC-T4.50")], "cursor": ""}
                ).encode()
            return json.dumps({"markets": [k_market()], "cursor": "abc"}).encode()
        if self.fail:
            raise OSError("HTTP 451")
        if "/tags/slug/" in u.path:
            return json.dumps({"id": "100196", "slug": u.path.rsplit("/", 1)[1]}).encode()
        if u.path.endswith("/events/keyset"):
            if "after_cursor" in q:
                return json.dumps(p_events([], None)).encode()
            broken = [p_market(f"b{i}", outcomePrices=None) for i in range(self.bad)]
            ok = p_market(f"m{uuid.uuid4().hex[:8]}")
            return json.dumps(p_events([ok, *broken], "c1")).encode()
        raise AssertionError(req.full_url)


def test_pedidos_paginan_y_respetan_pausas() -> None:
    cfg = replace(CFG, kalshi=replace(CFG.kalshi, enabled=True))
    op, pauses = Opener(), list[float]()
    client = pm.Client(cfg.common, op, pauses.append)
    qs = pm.fetch_kalshi(cfg.kalshi, client, lambda: NOW, [])
    assert [q.market_id for q in qs] == ["KXFED-26DEC-T4.25", "KXFED-26DEC-T4.50"]
    assert len(op.urls) == 3 and len(pauses) == 2
    assert all(u.startswith("https://external-api.kalshi.com/trade-api/v2/") for u in op.urls)
    assert "series_ticker=KXFED" in op.urls[1] and "status=open" in op.urls[1]
    pq = pm.fetch_polymarket(
        CFG.polymarket, pm.Client(CFG.common, Opener(), lambda _: None), lambda: NOW, []
    )
    assert len(pq) == 2 and {q.tag for q in pq} == {"fed-rates", "geopolitics"}


def test_polymarket_tope_de_mal_formados() -> None:
    def fetch(n: int, cap: int) -> tuple[list[pm.Quote], list[str]]:
        common = replace(CFG.common, max_bad_markets=cap)
        bad: list[str] = []
        client = pm.Client(common, Opener(bad_polymarket=n), lambda _: None)
        return pm.fetch_polymarket(CFG.polymarket, client, lambda: NOW, bad), bad

    qs, bad = fetch(1, 2)  # dos etiquetas: 2 salteados, dentro del tope
    assert len(qs) == 2 and len(bad) == 2
    with pytest.raises(PredictionMarketsError, match="tope 3"):
        fetch(2, 3)  # 4 salteados > 3


@pytest.mark.pg
def test_corrida_guarda_una_plataforma_aunque_falle_la_otra() -> None:
    conn = psycopg.connect(os.environ["DATABASE_URL"], autocommit=True)
    now = datetime.now(UTC).replace(microsecond=0)
    cfg = replace(
        CFG,
        kalshi=replace(CFG.kalshi, enabled=True),
        polymarket=replace(CFG.polymarket, enabled=True),
    )
    logs: list[str] = []
    rep = pm.run(
        cfg, Opener(fail_polymarket=True), conn, lambda: now, logs.append, sleep=lambda _: None
    )
    assert rep.saved == {"kalshi": 2} and rep.failed == ["polymarket"]
    assert any("451" in m for m in logs)
    with pytest.raises(psycopg.errors.RaiseException):
        conn.execute("DELETE FROM prediction_market_quotes WHERE retrieved_at = %s", (now,))
    with pytest.raises(psycopg.errors.CheckViolation):
        q = pm.kalshi_quotes(
            parsed({"markets": [k_market()]}), "KXFED", {}, now + timedelta(hours=1)
        )
        pm.insert_quotes(conn, q)
