"""Buques tanque: carga estimada, almacenamiento flotante, sanciones y foto (#1048)."""

import json
from dataclasses import asdict, replace
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.tankers.__main__ import main
from cfds_intel.tankers.cargo import DraughtStats, estimate_load, round_significant
from cfds_intel.tankers.config import TankersConfigError, load_config
from cfds_intel.tankers.sanctions import Matcher, SanctionsError, fetch_sdn, parse_sdn
from cfds_intel.tankers.snapshot import Position, VesselInput, build_rows, draught_stats
from cfds_intel.tankers.storage import Fix, is_floating_storage, stationary_since

ROOT = Path(__file__).resolve().parents[2]
TEXT = (ROOT / "config" / "tankers.toml").read_text()
CFG = load_config(TEXT)
EST = CFG.estimate
NOW = datetime(2026, 12, 1, 12, 0, tzinfo=UTC)
# La config con la lista SDN apagada: el interruptor tiene que seguir cortando todo pedido.
TEXT_OFF = TEXT.replace("enabled = true", "enabled = false", 1)


def schema(name: str) -> Draft202012Validator:
    return Draft202012Validator(
        json.loads((ROOT / "contracts" / f"{name}.schema.json").read_text())
    )


def iso(d: datetime | None) -> str | None:
    return None if d is None else d.strftime("%Y-%m-%dT%H:%M:%SZ")


# --- config ---------------------------------------------------------------------------------


def test_config_valida_y_sanciones_encendidas() -> None:
    assert CFG.sanctions.enabled is True  # ADR 0024 aprobado por el dueño (#1074)
    assert CFG.floating_storage.min_days == 7
    assert CFG.estimate.size_classes[0].name == "VLCC"
    with pytest.raises(TankersConfigError):
        load_config(TEXT.replace("min_days = 7", "min_days = 99"))
    with pytest.raises(TankersConfigError):
        load_config(TEXT.replace('url = "https://', 'url = "http://'))
    with pytest.raises(TankersConfigError):
        load_config(TEXT.replace('"tanker"]', '"gas_lng"]'))
    with pytest.raises(TankersConfigError):
        load_config(TEXT.replace("partly_laden_from = 0.25", "partly_laden_from = 0.9"))


# --- carga estimada -------------------------------------------------------------------------


def test_vlcc_cargado_y_en_lastre() -> None:
    laden = estimate_load(330, 60, 20.5, 0, None, NOW, EST)
    assert laden.size_class == "VLCC"
    assert laden.state == "laden"
    assert laden.basis == "class"
    assert laden.deadweight_t is not None and 250_000 < laden.deadweight_t < 400_000
    assert laden.cargo_t is not None and laden.barrels_low is not None
    assert laden.barrels_high is not None and laden.barrels_low < laden.barrels_high
    ballast = estimate_load(330, 60, 9.5, 0, None, NOW, EST)
    assert ballast.state == "ballast"
    partly = estimate_load(330, 60, 14.0, 0, None, NOW, EST)
    assert partly.state == "partly_laden"


def test_casos_desconocidos_dicen_por_que() -> None:
    assert (
        estimate_load(None, None, 10, 0, None, NOW, EST).reason == "el buque no declara sus medidas"
    )
    no_draught = estimate_load(250, 44, None, 0, None, NOW, EST)
    assert no_draught.state == "unknown" and no_draught.size_class is not None
    assert estimate_load(330, 60, 2.0, 0, None, NOW, EST).state == "unknown"  # calado imposible
    moored = estimate_load(330, 60, 20.0, EST.moored_status, None, NOW, EST)
    assert moored.state == "unknown" and moored.reason is not None and "amarrado" in moored.reason


def test_barcaza_fluvial_tiene_su_propio_rango() -> None:
    e = estimate_load(110, 11.4, 3.3, 0, None, NOW, EST)
    assert e.size_class == EST.inland_barge.name
    assert e.state == "laden"
    assert e.ballast_draught_m == EST.inland_barge.ballast_draught_m


def test_historia_propia_reemplaza_a_la_clase_y_aviso_de_calado_viejo() -> None:
    stats = DraughtStats(
        min=8.0,
        max=19.0,
        count=4,
        first_at=NOW - timedelta(days=60),
        last_change_at=NOW - timedelta(days=40),
    )
    e = estimate_load(330, 60, 19.0, 0, stats, NOW, EST)
    assert e.basis == "history"
    assert e.load_fraction == 1.0
    assert e.warning is not None and "40 días" in e.warning
    short = replace(stats, last_change_at=stats.first_at + timedelta(days=3))
    assert estimate_load(330, 60, 19.0, 0, short, NOW, EST).basis == "class"


def test_round_significant() -> None:
    assert round_significant(1_899_999.99, 3) == 1_900_000
    assert round_significant(0, 3) == 0


# --- almacenamiento flotante ------------------------------------------------------------------


def fixes(days: float, every_h: float = 6, sog: float = 0.1) -> list[Fix]:
    n = int(days * 24 / every_h)
    return [Fix(NOW - timedelta(hours=i * every_h), sog, 0) for i in range(n + 1)]


def test_quieto_ocho_dias_cargado_es_posible_almacenamiento() -> None:
    fs = CFG.floating_storage
    since = stationary_since(fixes(8), fs, EST.moored_status)
    assert since == NOW - timedelta(days=8)
    assert is_floating_storage("laden", since, NOW, fs)
    assert not is_floating_storage("ballast", since, NOW, fs)
    assert not is_floating_storage("laden", NOW - timedelta(days=3), NOW, fs)


def test_movimiento_hueco_o_amarre_cortan_la_racha() -> None:
    fs = CFG.floating_storage
    moving = [Fix(NOW, 12.0, 0), *fixes(8)[1:]]
    assert stationary_since(moving, fs, EST.moored_status) is None
    gap = [Fix(NOW, 0.1, 0), Fix(NOW - timedelta(hours=60), 0.1, 0)]
    assert stationary_since(gap, fs, EST.moored_status) == NOW
    moored = [Fix(NOW, 0.0, EST.moored_status)]
    assert stationary_since(moored, fs, EST.moored_status) is None
    assert stationary_since([], fs, EST.moored_status) is None


# --- sanciones ------------------------------------------------------------------------------

SDN = (
    '36,"BANK X","-0-","SDGT","-0-","-0-","-0-","-0-","-0-","-0-","-0-","-0-"\n'
    '101,"TANKER ONE","vessel","IRAN] [SDGT","-0-","ABCD","Crude Oil Tanker","-0-","-0-",'
    '"Panama","-0-","Vessel Registration Identification IMO 9123456; MMSI 538000001."\n'
    '102,"TANKER TWO","vessel","RUSSIA-EO14024","-0-","-0-","-0-","-0-","-0-","-0-","-0-",'
    '"MMSI 538000002."\n'
    '103,"NO ID","vessel","IRAN","-0-","-0-","-0-","-0-","-0-","-0-","-0-","-0-"\n'
)


def test_parse_sdn_solo_buques_con_identificador() -> None:
    vs = parse_sdn(SDN)
    assert [v.ent_num for v in vs] == [101, 102]
    assert vs[0].imo == 9123456 and vs[0].mmsi == "538000001"
    assert vs[0].programs == ("IRAN", "SDGT")
    assert vs[0].vessel_type == "Crude Oil Tanker"
    assert vs[1].imo is None
    with pytest.raises(SanctionsError):
        parse_sdn('1,"X","individual","Y","-0-","-0-","-0-","-0-","-0-","-0-","-0-","-0-"\n')
    sv = schema("sanctioned_vessel.v1")
    for v in vs:
        sv.validate(
            {
                "list_source": "ofac_sdn",
                "available_at": iso(NOW),
                "retrieved_at": iso(NOW),
                "ent_num": v.ent_num,
                "name": v.name,
                "programs": ", ".join(v.programs),
                "vessel_type": v.vessel_type,
                "imo": v.imo,
                "mmsi": v.mmsi,
            }
        )


def test_cruce_por_imo_y_mmsi_sin_contradiccion() -> None:
    m = Matcher.of(parse_sdn(SDN))
    assert m.lookup(9123456, "999999999") is not None  # IMO gana
    assert m.lookup(None, "538000002") is not None
    assert m.lookup(9999999, "538000002") is not None  # la lista no tiene IMO: no contradice
    assert m.lookup(9999999, "538000001") is None  # MMSI reasignado: los IMO difieren
    assert m.lookup(None, "111111111") is None


def test_fetch_apagado_no_pide_nada() -> None:
    off = load_config(TEXT_OFF).sanctions
    assert off.enabled is False
    with pytest.raises(SanctionsError):
        fetch_sdn(off)


# --- foto -----------------------------------------------------------------------------------


def vessel(
    mmsi: str = "538000001", imo: int | None = 9123456, days_still: float = 8
) -> VesselInput:
    pos = [
        Position(f.at, 25.9, 56.6, "chokepoint6", f.sog, f.nav_status) for f in fixes(days_still)
    ]
    return VesselInput(
        mmsi=mmsi,
        imo=imo,
        name="TANKER ONE",
        category="tanker_crude",
        length_m=330,
        beam_m=60,
        draught=20.5,
        draughts=[(NOW - timedelta(days=20), 20.5)],
        positions=pos,
    )


def test_foto_completa_valida_el_contrato() -> None:
    old = replace(
        vessel("538000009", None), positions=[Position(NOW - timedelta(hours=30), 0, 0, "x", 0, 0)]
    )
    future = replace(
        vessel("538000008", None), positions=[Position(NOW + timedelta(hours=1), 0, 0, "x", 0, 0)]
    )
    m = Matcher.of(parse_sdn(SDN))
    rows = build_rows([vessel(), old, future], m, NOW - timedelta(days=2), NOW, CFG)
    assert len(rows) == 1  # el viejo y el del futuro no entran
    r = rows[0]
    assert r.load_state == "laden" and r.floating_storage
    assert r.sanction_name == "TANKER ONE" and r.sanction_programs == "IRAN, SDGT"
    assert r.position_at == NOW
    doc = asdict(r) | {
        k: iso(getattr(r, k))
        for k in ("computed_at", "position_at", "stationary_since", "sanction_list_at")
    }
    schema("tanker_estimate.v1").validate(doc)
    no_list = build_rows([vessel()], None, None, NOW, CFG)[0]
    assert no_list.sanction_name is None and no_list.sanction_list_at is None


def test_foto_no_mira_el_futuro() -> None:
    v = vessel()
    later = replace(v, draughts=[*v.draughts, (NOW + timedelta(hours=1), 9.0)])
    assert build_rows([v], None, None, NOW, CFG) == build_rows([later], None, None, NOW, CFG)


def test_draught_stats() -> None:
    assert draught_stats([]) is None
    t0 = NOW - timedelta(days=10)
    s = draught_stats([(t0, 10.0), (t0 + timedelta(days=1), 10.0), (t0 + timedelta(days=5), 18.0)])
    assert s is not None
    assert (s.min, s.max, s.count, s.first_at) == (10.0, 18.0, 2, t0)
    assert s.last_change_at == t0 + timedelta(days=5)


# --- comando --------------------------------------------------------------------------------


def test_main_uso_maquina_de_datos_y_sanciones_apagadas(
    capsys: pytest.CaptureFixture[str], tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    off = tmp_path / "tankers.toml"
    off.write_text(TEXT_OFF)
    monkeypatch.setattr("cfds_intel.tankers.__main__.CONFIG", off)
    assert main(["x"], {}) == 2
    assert main(["x", "snapshot"], {}) == 2

    def no_db() -> object:
        raise AssertionError("no tiene que conectarse")

    assert main(["x", "sanctions"], {"CFDS_DATA_MACHINE": "1"}, connect=no_db) == 0  # type: ignore[arg-type]
    assert "apagado" in capsys.readouterr().out
