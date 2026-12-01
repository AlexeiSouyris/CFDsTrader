"""Estado de un paso según el AIS en vivo (#1032): función pura, sin base de datos."""

import json
from dataclasses import asdict
from datetime import UTC, datetime, timedelta
from pathlib import Path

from jsonschema import Draft202012Validator

from cfds_intel.chokepoints.config import load_config
from cfds_intel.chokepoints.status import Feed, compute, coverage

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "chokepoints.toml").read_text())
S = CFG.ais.status
STALE = CFG.ais.stale_minutes
NOW = datetime(2026, 12, 1, 12, 0, tzinfo=UTC)
LIVE = Feed(NOW - timedelta(minutes=1), None)
ALL_HOURS = set(range(24 * (S.baseline_days + 1)))


def hits(per_day: dict[int, int]) -> dict[int, list[tuple[int, str]]]:
    """`n` buques distintos en la ventana de cada día (más uno repetido, que no suma)."""
    out: dict[int, list[tuple[int, str]]] = {}
    for d, n in per_day.items():
        rows = [(d * 24 + (i % S.window_hours), f"{d:02d}{i:07d}") for i in range(n)]
        if rows:
            rows.append(rows[0])
        out[d] = rows
    return out


def base(n_now: int, n_ref: int = 20) -> dict[int, list[tuple[int, str]]]:
    return hits({0: n_now} | {d: n_ref for d in range(1, S.baseline_days + 1)})


def test_estados_por_cociente() -> None:
    assert compute(S, STALE, "chokepoint6", NOW, base(20), ALL_HOURS, LIVE).state == "normal"
    assert compute(S, STALE, "chokepoint6", NOW, base(10), ALL_HOURS, LIVE).state == "reducido"
    r = compute(S, STALE, "chokepoint6", NOW, base(2), ALL_HOURS, LIVE)
    assert (r.state, r.n_recent, r.baseline_median, r.ratio) == ("casi_cerrado", 2, 20.0, 0.1)
    assert r.share_as_low == 0.0 and r.reason is None


def test_fuente_caida_es_sin_datos_no_cerrado() -> None:
    feed = Feed(NOW - timedelta(minutes=STALE + 1), NOW - timedelta(minutes=STALE))
    r = compute(S, STALE, "chokepoint6", NOW, base(0), ALL_HOURS, feed)
    assert (r.state, r.reason, r.ratio) == ("sin_datos", "fuente caída", None)
    assert r.feed_down_since == NOW - timedelta(minutes=STALE)
    r = compute(S, STALE, "chokepoint6", NOW, base(0), ALL_HOURS, Feed(None, None))
    assert r.reason == "fuente caída"


def test_huecos_y_linea_base_corta() -> None:
    no_now = ALL_HOURS - set(range(S.window_hours))
    r = compute(S, STALE, "chokepoint6", NOW, base(0), no_now, LIVE)
    assert (r.state, r.coverage) == ("sin_datos", 0.0)
    only_now = set(range(S.window_hours))
    r = compute(S, STALE, "chokepoint6", NOW, base(0), only_now, LIVE)
    assert (r.state, r.reason, r.baseline_windows) == ("sin_datos", "línea base insuficiente", 0)


def test_fuente_nueva_rehace_la_linea_base() -> None:
    """ADR 0025: tras cambiar de fuente, las entradas salen solo de la nueva (sin historia), así
    que el estado queda «línea base insuficiente» hasta juntar `min_baseline_windows` días."""
    only_now = set(range(S.window_hours))
    r = compute(S, STALE, "chokepoint6", NOW, base(0), only_now, LIVE, "datalastic")
    assert (r.source, r.state, r.reason) == ("datalastic", "sin_datos", "línea base insuficiente")
    days = set(range(24 * (S.min_baseline_windows + 1)))
    r = compute(S, STALE, "chokepoint6", NOW, base(20), days, LIVE, "datalastic")
    assert r.baseline_windows == S.min_baseline_windows and r.state != "sin_datos"


def test_muestra_chica() -> None:
    r = compute(S, STALE, "chokepoint6", NOW, base(0, n_ref=1), ALL_HOURS, LIVE)
    assert (r.state, r.reason) == ("sin_datos", "muestra chica")


def test_cobertura_por_ventana() -> None:
    assert coverage({0, 1, 2}, 0, 6) == 0.5
    assert coverage({24, 25}, 1, 2) == 1.0


def test_valida_contra_el_contrato() -> None:
    schema = json.loads((ROOT / "contracts" / "chokepoint_ais_status.v1.schema.json").read_text())
    r = compute(S, STALE, "chokepoint6", NOW, base(10), ALL_HOURS, LIVE)
    utc = "2026-12-01T12:00:00Z"
    doc = asdict(r) | {"computed_at": utc, "feed_last_message_at": utc, "feed_down_since": None}
    Draft202012Validator(schema).validate(doc)
