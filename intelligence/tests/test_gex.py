"""GEX del SPX (ADR 0026, #1085): config, lectura de la cadena, cálculo, base y comando."""

import json
import math
from datetime import UTC, date, datetime
from decimal import Decimal
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.gex import __main__ as cli
from cfds_intel.gex.basis import compute_basis, spot_at
from cfds_intel.gex.chain import Quote, parse_chain, parse_osi
from cfds_intel.gex.config import GexConfig, GexError, load_config
from cfds_intel.gex.levels import bs_gamma, compute, select
from cfds_intel.gex.store import snapshot_doc

ROOT = Path(__file__).resolve().parents[2]
CONFIG_TEXT = (ROOT / "config" / "gex.toml").read_text()
FIXTURE = (Path(__file__).parent / "fixtures" / "gex_chain_synthetic.json").read_text()
NOW = datetime(2026, 12, 1, 13, 0, tzinfo=UTC)  # martes, antes de la apertura

TEST_FIELDS = """[source.fields]
options_path = "payload.contracts"
spot_path = "payload.underlying_last"
symbol = "osi"
open_interest = "oi"
iv = "vol"
gamma = "g"
iv_unit = "percent"
"""


def schema(name: str) -> Draft202012Validator:
    return Draft202012Validator(
        json.loads((ROOT / "contracts" / f"{name}.schema.json").read_text())
    )


def cfg_with_fields(enabled: bool = False) -> GexConfig:
    head, _, rest = CONFIG_TEXT.partition("[source.fields]")
    _, _, tail = rest.partition("[schedule]")
    text = head + TEST_FIELDS + "\n[schedule]" + tail
    if enabled:
        text = text.replace("\nenabled = false", "\nenabled = true", 1)
    return load_config(text)


def test_real_config_is_off_and_fields_unverified() -> None:
    cfg = load_config(CONFIG_TEXT)
    assert cfg.source.enabled is False
    assert cfg.source.fields.missing()  # vacíos hasta ver una respuesta real
    with pytest.raises(GexError, match="sin verificar"):
        parse_chain(FIXTURE, cfg.source.fields)
    assert [t.label for t in cfg.basis.targets] == ["US500", "ES"]


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('url = "https://cdn.cboe.com/', 'url = "http://cdn.cboe.com/'),
        ("\nenabled = false", '\nenabled = "no"'),
        ('risk_free_rate = "0.04"', "risk_free_rate = 0.04"),
        ("top_n = 8", "top_n = 0"),
        ('table = "candles"', 'table = "otra"'),
        ('source = "databento"\n', ""),
    ],
)
def test_config_rejects(old: str, new: str) -> None:
    assert old in CONFIG_TEXT
    with pytest.raises(GexError):
        load_config(CONFIG_TEXT.replace(old, new, 1))


def test_osi() -> None:
    assert parse_osi("SPXW261204C06000000") == ("SPXW", date(2026, 12, 4), "C", Decimal(6000))
    assert parse_osi("SPX 261218P05912500")[3] == Decimal("5912.5")
    for bad in ["SPX261204X06000000", "SPXW261304C06000000", "6000C", "SPXW261204C00000000"]:
        with pytest.raises(GexError):
            parse_osi(bad)


def test_parse_chain_fixture() -> None:
    chain = parse_chain(FIXTURE, cfg_with_fields().source.fields)
    assert chain.spot == Decimal(6000)
    assert len(chain.quotes) == 16
    q = next(q for q in chain.quotes if q.symbol == "SPX261218C06000000")
    assert (q.root, q.iv, q.gamma) == ("SPX", Decimal("0.17"), Decimal("0.0021"))
    zero_iv = next(q for q in chain.quotes if q.symbol == "SPX261218P05900000")
    assert zero_iv.iv is None  # 0 en la fuente = sin IV; no se inventa
    doc = q.to_contract("cboe_delayed", "SPX", NOW, chain.spot)
    schema("option_chain_quote.v1").validate(doc)


@pytest.mark.parametrize(
    "mutate",
    [
        lambda d: d["payload"].pop("underlying_last"),
        lambda d: d["payload"].update(contracts=[]),
        lambda d: d["payload"]["contracts"].append(dict(d["payload"]["contracts"][0])),
        lambda d: d["payload"]["contracts"][0].update(oi=-1),
        lambda d: d["payload"]["contracts"][0].update(oi="NaN"),
        lambda d: d["payload"]["contracts"][0].update(osi="nada"),
        lambda d: d["payload"]["contracts"][0].update(g=-0.1),
    ],
)
def test_parse_chain_rejects_corrupt(mutate: object) -> None:
    d = json.loads(FIXTURE)
    mutate(d)  # type: ignore[operator]
    with pytest.raises(GexError):
        parse_chain(json.dumps(d), cfg_with_fields().source.fields)


def test_parse_chain_rejects_html() -> None:
    with pytest.raises(GexError, match="HTML"):
        parse_chain(
            "<!DOCTYPE html><title>Attention Required!</title>", cfg_with_fields().source.fields
        )


def test_bs_gamma_known_value_and_edges() -> None:
    # ATM, T = 1, sigma = 0.2, r = q = 0: gamma = φ(0.1) / (S sigma) = 0.396953 / 20.
    assert math.isclose(bs_gamma(100, 100, 1, 0.2, 0, 0), 0.3969525 / 20, rel_tol=1e-6)
    assert bs_gamma(100, 100, 0, 0.2, 0, 0) == 0.0
    assert bs_gamma(100, 100, 1, 0, 0, 0) == 0.0


def test_compute_on_fixture() -> None:
    cfg = cfg_with_fields()
    chain = parse_chain(FIXTURE, cfg.source.fields)
    used = select(chain, NOW, cfg)
    symbols = {u.quote.symbol for u in used}
    assert len(used) == 12
    assert "SPXW261130C06000000" not in symbols  # vencido
    assert "SPXW261204C07500000" not in symbols  # fuera de rango
    assert "SPX261218C06100000" not in symbols  # OI 0
    assert "SPX261218P05900000" not in symbols  # sin IV ni gamma
    r = compute(chain, NOW, cfg)
    assert r.gamma_source == "mixed"
    assert r.call_wall == Decimal(6100)
    assert r.put_wall == Decimal(5900)
    for s in r.strikes:
        assert s.call_gex >= 0 >= s.put_gex
    assert r.total_gex == sum((s.net_gex for s in r.strikes), Decimal(0))
    assert r.regime == ("positive" if r.total_gex > 0 else "negative")
    # Calls arriba y puts abajo: el perfil cambia de signo entre los dos lados.
    assert r.zero_gamma is not None and Decimal(5800) < r.zero_gamma < Decimal(6200)
    assert len(r.top_levels) == cfg.levels.top_n or len(r.top_levels) == len(r.strikes)
    assert list(r.top_levels) == sorted(r.top_levels)
    # Pura: misma entrada, misma salida.
    assert compute(chain, NOW, cfg) == r


def test_gex_formula_one_contract() -> None:
    cfg = cfg_with_fields()
    q = Quote(
        "SPX261218P06000000",
        "SPX",
        date(2026, 12, 18),
        "P",
        Decimal(6000),
        Decimal(10),
        None,
        Decimal("0.002"),
    )
    from cfds_intel.gex.chain import Chain

    r = compute(Chain(Decimal(6000), (q,)), NOW, cfg)
    # 10 * 0.002 * 100 * 6000² * 0.01 = 720 000, negativo por ser put.
    assert r.total_gex == Decimal(-720000)
    assert r.regime == "negative"
    assert r.call_wall is None and r.put_wall == Decimal(6000)


def test_spot_at_is_previous_cash_close() -> None:
    cfg = load_config(CONFIG_TEXT)
    assert spot_at(NOW, cfg.basis, cfg.schedule) == datetime(2026, 11, 30, 21, 0, tzinfo=UTC)
    monday = datetime(2026, 11, 30, 13, 0, tzinfo=UTC)
    assert spot_at(monday, cfg.basis, cfg.schedule) == datetime(2026, 11, 27, 21, 0, tzinfo=UTC)
    summer = datetime(2026, 6, 2, 12, 0, tzinfo=UTC)
    assert spot_at(summer, cfg.basis, cfg.schedule) == datetime(2026, 6, 1, 20, 0, tzinfo=UTC)


def test_basis_and_snapshot_contract() -> None:
    cfg = cfg_with_fields()
    chain = parse_chain(FIXTURE, cfg.source.fields)
    end = datetime(2026, 11, 30, 21, 0, tzinfo=UTC)
    b = compute_basis("ES", chain.spot, (end, Decimal("6031.25")))
    assert b is not None and b.basis == Decimal("31.25")
    assert compute_basis("US500", chain.spot, None) is None
    doc = snapshot_doc(cfg, NOW, end, compute(chain, NOW, cfg), [b])
    schema("gex_snapshot.v1").validate(doc)
    empty = snapshot_doc(
        cfg,
        NOW,
        end,
        compute(parse_chain(FIXTURE, cfg.source.fields).__class__(Decimal(6000), ()), NOW, cfg),
        [],
    )
    schema("gex_snapshot.v1").validate(empty)
    assert empty["regime"] == "neutral" and empty["zero_gamma"] is None


def test_cli_off_makes_no_request(capsys: pytest.CaptureFixture[str]) -> None:
    def boom(_: GexConfig) -> str:
        raise AssertionError("apagado no pide nada")

    def no_db() -> object:
        raise AssertionError("apagado no se conecta")

    code = cli.main(["snapshot"], {"CFDS_DATA_MACHINE": "1"}, no_db, NOW, boom)  # type: ignore[arg-type]
    assert code == 0
    assert "apagado" in capsys.readouterr().out
    assert cli.main(["x"], {"CFDS_DATA_MACHINE": "1"}) == 2
    assert cli.main(["snapshot"], {}) == 2


def test_schedule_window_and_too_late() -> None:
    sch = load_config(CONFIG_TEXT).schedule
    assert cli.due(datetime(2026, 12, 1, 12, 5, tzinfo=UTC), sch)
    assert not cli.due(datetime(2026, 12, 1, 12, 30, tzinfo=UTC), sch)
    assert not cli.too_late(NOW, sch)
    assert cli.too_late(datetime(2026, 12, 1, 15, 0, tzinfo=UTC), sch)
