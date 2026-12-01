"""Ingesta de la EIA (ADR 0021, #877), sin red ni base: páginas reales guardadas y respuestas de
la API inventadas (la clave no existe todavía y ningún test la usa)."""

import io
import json
import urllib.error
import urllib.request
from datetime import UTC, date, datetime, time, timedelta
from decimal import Decimal
from pathlib import Path
from typing import Any, cast

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.energy import __main__ as cli
from cfds_intel.energy.api import (
    Client,
    EiaApiError,
    EiaRateLimitError,
    MissingKeyError,
    Point,
    parse_response,
    redact,
    require_key,
    source_url,
)
from cfds_intel.energy.archive import archive_releases, parse_line
from cfds_intel.energy.config import EiaConfig, EiaConfigError, load_config
from cfds_intel.energy.live import due_reads
from cfds_intel.energy.schedule import (
    AltRelease,
    Release,
    ScheduleError,
    effective,
    out_of_cycle_release,
    parse_release_header,
    parse_wngsr_schedule,
    parse_wpsr_schedule,
    plan_releases,
    standard_release,
)
from cfds_intel.energy.values import LookAheadError, build_values
from cfds_intel.utc import utc_z

ROOT = Path(__file__).resolve().parents[2]
FIX = Path(__file__).parent / "fixtures"
CONFIG_TEXT = (ROOT / "config" / "eia.toml").read_text()
FAKE_KEY = "fake-eia-key-0000"


@pytest.fixture(scope="module")
def cfg() -> EiaConfig:
    return load_config(CONFIG_TEXT)


def utc(y: int, mo: int, d: int, h: int = 0, mi: int = 0, s: int = 0) -> datetime:
    return datetime(y, mo, d, h, mi, s, tzinfo=UTC)


def rel(
    week: date,
    at: datetime,
    *,
    report: str = "wpsr",
    status: str = "scheduled",
    published: datetime | None = None,
    rule: str = "schedule_standard",
) -> Release:
    return Release(
        report,
        week,
        status,
        at,
        published or utc(2026, 1, 1),
        rule,
        "https://www.eia.gov/petroleum/supply/weekly/schedule.php",
    )


# --- Config ----------------------------------------------------------------------------------


def test_config_has_the_eight_adr_series(cfg: EiaConfig) -> None:
    assert [s.id for s in cfg.series] == [
        "PET.WCESTUS1.W",
        "PET.W_EPC0_SAX_YCUOK_MBBL.W",
        "PET.WCSSTUS1.W",
        "PET.WGTSTUS1.W",
        "PET.WDISTUS1.W",
        "PET.WCRFPUS2.W",
        "PET.WPULEUS3.W",
        "NG.NW2_EPG0_SWO_R48_BCF.W",
    ]
    assert [s.id for s in cfg.series_of("wngsr")] == ["NG.NW2_EPG0_SWO_R48_BCF.W"]
    assert cfg.reports["wpsr"].release_time == time(10, 30)
    assert cfg.min_interval_secs >= 1


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('base_url = "https://api.eia.gov/v2/seriesid/"', 'base_url = "http://api.eia.gov/v2/"'),
        ("min_interval_secs = 1.0", "min_interval_secs = 0.2"),
        ("release_weekday = 2", "release_weekday = 4"),
        ('unit = "bcf"', 'unit = "tcf"'),
        ('id = "PET.WCESTUS1.W"', 'id = "PET.WCESTUS1"'),
        ("retry_minutes = [10, 30, 90, 150]", "retry_minutes = [30, 10]"),
    ],
)
def test_bad_config_is_rejected(old: str, new: str) -> None:
    assert old in CONFIG_TEXT
    with pytest.raises(EiaConfigError):
        load_config(CONFIG_TEXT.replace(old, new, 1))


# --- Hora normal y cambio de hora (zoneinfo) --------------------------------------------------


@pytest.mark.parametrize(
    ("week", "expected"),
    [
        # EE. UU. pasa a horario de verano el domingo 8-3-2026: 10:30 ET = 15:30 UTC → 14:30 UTC.
        (date(2026, 2, 27), utc(2026, 3, 4, 15, 30)),
        (date(2026, 3, 6), utc(2026, 3, 11, 14, 30)),
        # Y vuelve el domingo 1-11-2026: 14:30 UTC → 15:30 UTC.
        (date(2026, 10, 23), utc(2026, 10, 28, 14, 30)),
        (date(2026, 10, 30), utc(2026, 11, 4, 15, 30)),
    ],
)
def test_standard_release_follows_daylight_saving(
    cfg: EiaConfig, week: date, expected: datetime
) -> None:
    assert standard_release(cfg.reports["wpsr"], week, cfg.tz) == expected


def test_wngsr_standard_is_thursday(cfg: EiaConfig) -> None:
    assert standard_release(cfg.reports["wngsr"], date(2026, 3, 6), cfg.tz) == utc(
        2026, 3, 12, 14, 30
    )


def test_week_must_end_on_friday(cfg: EiaConfig) -> None:
    with pytest.raises(ScheduleError, match="no es viernes"):
        standard_release(cfg.reports["wpsr"], date(2026, 3, 5), cfg.tz)


# --- Feriados (páginas de calendario reales, leídas el 29-11-2026) ----------------------------


def test_wpsr_schedule_page_holidays() -> None:
    exc = parse_wpsr_schedule((FIX / "eia_wpsr_schedule_2026-11-29.html").read_text())
    assert len(exc) == 13
    # Veterans Day: datos al 6-11-2026 publicados el jueves 12-11-2026 a las 12:00 ET (ADR 0021).
    assert AltRelease(date(2026, 11, 6), date(2026, 11, 12), time(12, 0)) in exc


def test_wngsr_schedule_page_maps_dates_to_weeks(cfg: EiaConfig) -> None:
    exc = parse_wngsr_schedule(
        (FIX / "eia_wngsr_schedule_2026-11-29.html").read_text(), cfg.reports["wngsr"]
    )
    by_day = {e.day: e for e in exc}
    # "(Updated)" se ignora; el día de duelo de enero de 2025 adelantó la semana al 3-1-2025.
    assert by_day[date(2025, 1, 8)].period_end == date(2025, 1, 3)
    # El lunes 29-12-2025 podría ser del jueves 25-12 o del 1-1; el 1-1 lo toma el 31-12.
    assert by_day[date(2025, 12, 29)].period_end == date(2025, 12, 19)
    assert by_day[date(2025, 12, 31)].period_end == date(2025, 12, 26)
    # Thanksgiving 2026: semana al 20-11 publicada el miércoles 25-11 a las 12:00.
    assert by_day[date(2026, 11, 25)] == AltRelease(
        date(2026, 11, 20), date(2026, 11, 25), time(12)
    )


def test_wngsr_ambiguous_date_fails(cfg: EiaConfig) -> None:
    html = (
        "<table><tr><th>Alternate release date</th><th>Release day</th><th>Release time</th>"
        "<th>Holiday</th></tr><tr><td>December 29, 2025</td><td>Monday</td><td>12:00 p.m.</td>"
        "<td>X</td></tr></table>"
    )
    with pytest.raises(ScheduleError, match="a qué semana"):
        parse_wngsr_schedule(html, cfg.reports["wngsr"])


def test_schedule_page_with_wrong_weekday_fails() -> None:
    html = (FIX / "eia_wpsr_schedule_2026-11-29.html").read_text()
    with pytest.raises(ScheduleError, match="no es"):
        parse_wpsr_schedule(html.replace("<td>Thursday</td>", "<td>Friday</td>", 1))


def test_schedule_page_with_new_layout_fails() -> None:
    with pytest.raises(ScheduleError, match="encabezado"):
        parse_wpsr_schedule("<table><tr><th>Week</th><th>Date</th></tr></table>")


def test_plan_uses_holiday_time_and_standard_otherwise(cfg: EiaConfig) -> None:
    exc = parse_wpsr_schedule((FIX / "eia_wpsr_schedule_2026-11-29.html").read_text())
    seen = utc(2026, 11, 1, 12)
    rows = {r.period_end: r for r in plan_releases(cfg, "wpsr", exc, [], seen)}
    holiday = rows[date(2026, 11, 6)]
    assert holiday.scheduled_at == utc(2026, 11, 12, 17)  # 12:00 ET (invierno) = 17:00 UTC
    assert holiday.time_rule == "schedule_page"
    assert holiday.status == "scheduled"
    assert holiday.published_at == seen
    normal = rows[date(2026, 11, 13)]
    assert normal.scheduled_at == utc(2026, 11, 18, 15, 30)
    assert normal.time_rule == "schedule_standard"
    assert max(rows) == date(2026, 12, 25)  # horizon_weeks = 8


def test_plan_is_idempotent_and_reschedules_as_new_row(cfg: EiaConfig) -> None:
    seen = utc(2026, 11, 1, 12)
    first = plan_releases(cfg, "wpsr", [], [], seen)
    assert plan_releases(cfg, "wpsr", [], first, seen + timedelta(days=1)) == []
    # Una lectura nueva trae un feriado para una semana que ya tenía hora: fila nueva.
    later = seen + timedelta(days=2)
    exc = [AltRelease(date(2026, 11, 20), date(2026, 11, 26), time(12, 0))]
    rows = plan_releases(cfg, "wpsr", exc, first, later)
    assert [(r.period_end, r.status, r.published_at) for r in rows] == [
        (date(2026, 11, 20), "rescheduled", later)
    ]
    now = effective([*first, *rows], later + timedelta(minutes=1))
    assert now[("wpsr", date(2026, 11, 20))].scheduled_at == utc(2026, 11, 26, 17)
    # Antes de esa lectura, la hora vigente era la vieja (no se mira el futuro del calendario).
    before = effective([*first, *rows], later - timedelta(minutes=1))
    assert before[("wpsr", date(2026, 11, 20))].scheduled_at == utc(2026, 11, 25, 15, 30)


def test_plan_does_not_rewrite_a_release_that_already_happened(cfg: EiaConfig) -> None:
    seen = utc(2026, 11, 1, 12)
    first = plan_releases(cfg, "wpsr", [], [], seen)
    after = utc(2026, 11, 20)
    exc = [AltRelease(date(2026, 11, 6), date(2026, 11, 12), time(12, 0))]
    assert all(
        r.period_end != date(2026, 11, 6) for r in plan_releases(cfg, "wpsr", exc, first, after)
    )


# --- Atrasos: índice de informes viejos del WPSR ---------------------------------------------


def test_archive_index_standard_and_late_weeks(cfg: EiaConfig) -> None:
    rows = {
        r.period_end: r
        for r in archive_releases(cfg, (ROOT / "config/eia/wpsr_archive_index.txt").read_text())
    }
    assert len(rows) == 800
    assert min(rows) == date(2011, 7, 29)
    # Semana normal: miércoles 10:30 ET.
    assert rows[date(2026, 1, 2)].scheduled_at == utc(2026, 1, 7, 15, 30)
    assert rows[date(2026, 1, 2)].time_rule == "archive_date_standard"
    # Atraso (ADR 0021): datos al 3-11-2023 publicados el 15-11-2023 → final de ese día ET.
    late = rows[date(2023, 11, 3)]
    assert late.scheduled_at == utc(2023, 11, 16, 4, 59, 59)
    assert late.time_rule == "archive_date_end_of_day"
    # Feriado: jueves → también final del día, del lado seguro.
    assert rows[date(2026, 11, 6)].scheduled_at == utc(2026, 11, 13, 4, 59, 59)
    assert all(r.published_at == utc(2026, 11, 29, 22) for r in rows.values())


@pytest.mark.parametrize(
    "line",
    [
        "2023|November|15|4",  # el 4-11-2023 es sábado
        "2023|November|3|3",  # publicado el mismo día en que termina la semana
        "2023|Brumaire|15|3",
        "2023|November|15",
    ],
)
def test_archive_bad_line_fails(line: str) -> None:
    with pytest.raises(ScheduleError):
        parse_line(line)


def test_archive_year_rollover() -> None:
    assert parse_line("2026|January|7|12/26") == (date(2026, 1, 7), date(2025, 12, 26))


def test_archive_without_read_at_fails(cfg: EiaConfig) -> None:
    with pytest.raises(ScheduleError, match="read_at"):
        archive_releases(cfg, "2026|January|7|2\n")


# --- Publicación fuera de calendario ---------------------------------------------------------


def test_release_page_header() -> None:
    header = parse_release_header((FIX / "eia_wngsr_header_2026-11-29.html").read_text())
    assert header == (date(2026, 11, 20), date(2026, 11, 25), time(12, 0))


def wngsr_known(cfg: EiaConfig) -> list[Release]:
    exc = parse_wngsr_schedule(
        (FIX / "eia_wngsr_schedule_2026-11-29.html").read_text(), cfg.reports["wngsr"]
    )
    return plan_releases(cfg, "wngsr", exc, [], utc(2026, 11, 16))


def test_release_page_matching_calendar_adds_nothing(cfg: EiaConfig) -> None:
    header = parse_release_header((FIX / "eia_wngsr_header_2026-11-29.html").read_text())
    assert out_of_cycle_release(cfg, "wngsr", header, wngsr_known(cfg), utc(2026, 11, 29)) is None


def test_out_of_cycle_release_and_revised_value(cfg: EiaConfig) -> None:
    known = wngsr_known(cfg)
    # Revisión de ≥ 10 Bcf: lunes 30-11-2026 a las 2:00 p.m. ET, fuera de calendario.
    header = (date(2026, 11, 20), date(2026, 11, 30), time(14, 0))
    seen = utc(2026, 11, 30, 19, 30)
    ooc = out_of_cycle_release(cfg, "wngsr", header, known, seen)
    assert ooc is not None
    assert (ooc.status, ooc.scheduled_at, ooc.time_rule) == (
        "out_of_cycle",
        utc(2026, 11, 30, 19),
        "release_page",
    )
    assert out_of_cycle_release(cfg, "wngsr", header, [*known, ooc], seen) is None
    # No reemplaza a la publicación normal de la semana.
    assert effective([*known, ooc], seen)[("wngsr", date(2026, 11, 20))].scheduled_at == utc(
        2026, 11, 25, 17
    )
    # El valor revisado leído después vale desde la publicación fuera de calendario.
    gas = cfg.series_of("wngsr")[0]
    stored = {date(2026, 11, 20): Decimal("3900")}
    rows = build_values(
        gas,
        [Point(date(2026, 11, 20), Decimal("3911"))],
        [*known, ooc],
        stored,
        utc(2026, 11, 30, 20),
        source_url(cfg, gas),
    )
    assert [(r.vintage, r.released_at) for r in rows] == [("revised", utc(2026, 11, 30, 19))]


def test_out_of_cycle_for_unknown_week_fails(cfg: EiaConfig) -> None:
    with pytest.raises(ScheduleError, match="ninguna fila"):
        out_of_cycle_release(
            cfg, "wngsr", (date(2026, 11, 20), date(2026, 11, 30), time(14)), [], utc(2026, 12, 1)
        )


# --- Valores: primer dato, revisado y semana nueva antes de hora -----------------------------


def wpsr_calendar(cfg: EiaConfig) -> list[Release]:
    return plan_releases(cfg, "wpsr", [], [], utc(2026, 11, 1, 12))


def test_first_value_after_release(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    pts = [Point(date(2026, 11, 13), Decimal("431165"))]
    rows = build_values(crude, pts, wpsr_calendar(cfg), {}, utc(2026, 11, 18, 15, 32), "https://x")
    assert len(rows) == 1
    assert rows[0].vintage == "first"
    assert rows[0].released_at == utc(2026, 11, 18, 15, 30)
    # Otra lectura con el mismo valor no agrega nada.
    again = build_values(
        crude,
        pts,
        wpsr_calendar(cfg),
        {date(2026, 11, 13): Decimal("431165")},
        utc(2026, 11, 18, 15, 45),
        "https://x",
    )
    assert again == []


def test_history_load_is_always_revised(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    pts = [Point(date(2026, 11, 13), Decimal("431165"))]
    rows = build_values(
        crude, pts, wpsr_calendar(cfg), {}, utc(2026, 11, 18, 15, 32), "https://x", history=True
    )
    assert [(r.vintage, r.released_at) for r in rows] == [("revised", utc(2026, 11, 18, 15, 30))]


def test_value_read_after_next_release_is_revised(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    pts = [Point(date(2026, 11, 13), Decimal("431165"))]
    rows = build_values(crude, pts, wpsr_calendar(cfg), {}, utc(2026, 11, 25, 16), "https://x")
    assert [(r.vintage, r.released_at) for r in rows] == [("revised", utc(2026, 11, 18, 15, 30))]


def test_changed_value_is_revised_from_last_release(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    rows = build_values(
        crude,
        [Point(date(2026, 11, 13), Decimal("431000"))],
        wpsr_calendar(cfg),
        {date(2026, 11, 13): Decimal("431165")},
        utc(2026, 11, 25, 16),
        "https://x",
    )
    assert [(r.vintage, r.released_at) for r in rows] == [("revised", utc(2026, 11, 25, 15, 30))]


def test_new_week_before_its_release_time_fails(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    pts = [Point(date(2026, 11, 13), Decimal("1")), Point(date(2026, 11, 20), Decimal("2"))]
    # La semana al 20-11 sale el 25-11 a las 10:30 ET (15:30 UTC); la API ya la trae a las 15:00.
    with pytest.raises(LookAheadError, match="calendario está mal"):
        build_values(crude, pts, wpsr_calendar(cfg), {}, utc(2026, 11, 25, 15), "https://x")


def test_week_without_documented_release_has_null_released_at(cfg: EiaConfig) -> None:
    crude = cfg.series[0]
    rows = build_values(
        crude, [Point(date(1990, 1, 5), Decimal("350000"))], [], {}, utc(2026, 11, 29), "https://x"
    )
    assert [(r.vintage, r.released_at) for r in rows] == [("revised", None)]


def test_retrieved_at_needs_timezone(cfg: EiaConfig) -> None:
    with pytest.raises(ValueError, match="zona horaria"):
        build_values(cfg.series[0], [], [], {}, datetime(2026, 11, 29), "https://x")


# --- Respuesta de la API (inventada: la forma de /v2/seriesid/, sin números reales) -----------


def body(data: list[dict[str, Any]], total: int | None = None) -> bytes:
    resp: dict[str, Any] = {"data": data}
    if total is not None:
        resp["total"] = total
    return json.dumps({"response": resp}).encode()


def test_parse_response_reads_exact_decimals(cfg: EiaConfig) -> None:
    raw = (
        b'{"response": {"total": 3, "data": [{"period": "2026-11-20", "value": 93.1}, '
        b'{"period": "2026-11-13", "value": "431165"}, {"period": "2026-11-06", "value": null}]}}'
    )
    pts = parse_response(cfg.series[0], raw)
    assert pts == [
        Point(date(2026, 11, 13), Decimal("431165")),
        Point(date(2026, 11, 20), Decimal("93.1")),
    ]
    assert all(isinstance(p.value, Decimal) for p in pts)


@pytest.mark.parametrize(
    ("raw", "match"),
    [
        (body([{"period": "2026-11-19", "value": 1}]), "no es viernes"),
        (body([{"period": "2026-11-20", "value": "n/a"}]), "no es un número"),
        (body([{"period": "2026-11-20", "value": 1}], total=6000), "paginar"),
        (
            body([{"period": "2026-11-20", "value": 1}, {"period": "2026-11-20", "value": 2}]),
            "repetida",
        ),
        (b'{"error": "invalid series id"}', "error"),
        (b"<html>", "JSON"),
    ],
)
def test_parse_response_rejects_odd_answers(cfg: EiaConfig, raw: bytes, match: str) -> None:
    with pytest.raises(EiaApiError, match=match):
        parse_response(cfg.series[0], raw)


# --- La clave: ausente, nunca en logs, nunca guardada ----------------------------------------


def test_missing_key_is_a_clear_error() -> None:
    with pytest.raises(MissingKeyError, match="EIA_API_KEY"):
        require_key({})
    with pytest.raises(MissingKeyError):
        require_key({"EIA_API_KEY": "  "})


def test_cli_without_key_fails_before_connecting(capsys: pytest.CaptureFixture[str]) -> None:
    def no_db() -> Any:
        raise AssertionError("no tiene que conectarse")

    for cmd in ("history", "live"):
        assert cli.main(["eia", cmd], env={"CFDS_DATA_MACHINE": "1"}, connect=no_db) == 2
        assert "falta EIA_API_KEY" in capsys.readouterr().err


def test_cli_refuses_outside_data_machine(capsys: pytest.CaptureFixture[str]) -> None:
    def no_db() -> Any:
        raise AssertionError("no tiene que conectarse")

    assert cli.main(["eia", "archive"], env={}, connect=no_db) == 2
    assert "CFDS_DATA_MACHINE" in capsys.readouterr().err


def test_cli_usage() -> None:
    assert cli.main(["eia"], env={}) == 2
    assert cli.main(["eia", "borrar"], env={}) == 2


def test_redact_removes_key_everywhere() -> None:
    text = f"GET https://api.eia.gov/v2/seriesid/X?api_key={FAKE_KEY}&x=1 key={FAKE_KEY}"
    out = redact(text, FAKE_KEY)
    assert FAKE_KEY not in out
    assert "api_key=[REDACTED]&x=1" in out
    assert redact("https://a/?API_KEY=abc") == "https://a/?API_KEY=[REDACTED]"


def test_source_url_has_no_key(cfg: EiaConfig) -> None:
    url = source_url(cfg, cfg.series[1])
    assert url == "https://api.eia.gov/v2/seriesid/PET.W_EPC0_SAX_YCUOK_MBBL.W"
    assert "api_key" not in url


def failing_opener(exc: Exception) -> Any:
    def opener(req: urllib.request.Request, timeout: int) -> bytes:
        raise exc

    return opener


@pytest.mark.parametrize("code", [403, 429])
def test_rate_limit_stops_and_redacts(cfg: EiaConfig, code: int) -> None:
    url = f"https://api.eia.gov/v2/seriesid/PET.WCESTUS1.W?api_key={FAKE_KEY}"
    err = urllib.error.HTTPError(url, code, f"blocked {FAKE_KEY}", {}, io.BytesIO())  # type: ignore[arg-type]
    client = Client(cfg, FAKE_KEY, failing_opener(err))
    with pytest.raises(EiaRateLimitError) as info:
        client.fetch(cfg.series[0])
    assert FAKE_KEY not in str(info.value)
    assert "[REDACTED]" in str(info.value)
    assert info.value.__cause__ is None and info.value.__suppress_context__


def test_network_error_text_is_redacted(cfg: EiaConfig) -> None:
    url = f"https://api.eia.gov/v2/seriesid/PET.WCESTUS1.W?api_key={FAKE_KEY}"
    client = Client(cfg, FAKE_KEY, failing_opener(urllib.error.URLError(f"timeout on {url}")))
    with pytest.raises(EiaApiError) as info:
        client.fetch(cfg.series[0])
    assert FAKE_KEY not in str(info.value)
    assert "api_key=[REDACTED]" in str(info.value)


def test_cli_logs_never_show_the_key(capsys: pytest.CaptureFixture[str]) -> None:
    class Conn:
        def __enter__(self) -> "Conn":
            return self

        def __exit__(self, *a: object) -> None:
            return None

        def execute(self, *a: object) -> Any:
            class R:
                def fetchall(self) -> list[Any]:
                    return []

            return R()

    url = f"https://api.eia.gov/v2/seriesid/PET.WCESTUS1.W?api_key={FAKE_KEY}"
    opener = failing_opener(urllib.error.URLError(f"boom {url}"))
    env = {"CFDS_DATA_MACHINE": "1", "EIA_API_KEY": FAKE_KEY}
    assert cli.main(["eia", "history"], env=env, connect=cast(Any, Conn), opener=opener) == 1
    err = capsys.readouterr()
    assert FAKE_KEY not in err.err + err.out
    assert "[REDACTED]" in err.err


def test_client_sends_key_and_waits_between_requests(cfg: EiaConfig) -> None:
    seen: list[str] = []
    sleeps: list[float] = []
    clock = iter([100.0, 100.2, 100.2, 101.5])

    def opener(req: urllib.request.Request, timeout: int) -> bytes:
        seen.append(req.full_url)
        assert req.get_header("User-agent") == cfg.user_agent
        return body([{"period": "2026-11-20", "value": 1}])

    client = Client(cfg, FAKE_KEY, opener, sleeps.append, lambda: next(clock))
    client.fetch(cfg.series[0])
    client.fetch(cfg.series[1])
    assert seen[0] == f"https://api.eia.gov/v2/seriesid/PET.WCESTUS1.W?api_key={FAKE_KEY}"
    assert sleeps == [pytest.approx(0.8)]


# --- Lectura en vivo -------------------------------------------------------------------------


def test_due_reads_first_attempt_and_retries(cfg: EiaConfig) -> None:
    cal = wpsr_calendar(cfg)
    release = utc(2026, 11, 18, 15, 30)
    assert due_reads(cfg, cal, release) == []
    first = due_reads(cfg, cal, release + timedelta(minutes=1))
    assert [(d.release.period_end, d.attempt, d.last) for d in first] == [
        (date(2026, 11, 13), 0, False)
    ]
    assert due_reads(cfg, cal, release + timedelta(minutes=6)) == []
    retry = due_reads(cfg, cal, release + timedelta(minutes=1 + 30, seconds=20))
    assert [d.attempt for d in retry] == [2]
    last = due_reads(cfg, cal, release + timedelta(minutes=1 + 150))
    assert [(d.attempt, d.last) for d in last] == [(4, True)]
    assert due_reads(cfg, cal, release + timedelta(minutes=1 + 150 + 5)) == []


def test_due_reads_use_holiday_time(cfg: EiaConfig) -> None:
    exc = parse_wpsr_schedule((FIX / "eia_wpsr_schedule_2026-11-29.html").read_text())
    cal = plan_releases(cfg, "wpsr", exc, [], utc(2026, 11, 1, 12))
    # Miércoles normal: nada (la semana al 6-11 sale el jueves a las 12:00 ET).
    assert due_reads(cfg, cal, utc(2026, 11, 11, 15, 31)) == []
    due = due_reads(cfg, cal, utc(2026, 11, 12, 17, 1))
    assert [d.release.period_end for d in due] == [date(2026, 11, 6)]


# --- Contratos -------------------------------------------------------------------------------


def validator(name: str) -> Draft202012Validator:
    doc = json.loads((ROOT / "contracts" / f"{name}.v1.schema.json").read_text())
    Draft202012Validator.check_schema(doc)
    return Draft202012Validator(doc)


def test_rows_match_contracts(cfg: EiaConfig) -> None:
    for r in archive_releases(cfg, (ROOT / "config/eia/wpsr_archive_index.txt").read_text())[:5]:
        validator("eia_release").validate(r.to_contract())
    for r in wpsr_calendar(cfg):
        validator("eia_release").validate(r.to_contract())
    crude = cfg.series[0]
    rows = build_values(
        crude,
        [
            Point(date(1990, 1, 5), Decimal("350000")),
            Point(date(2026, 11, 13), Decimal("431165.5")),
        ],
        wpsr_calendar(cfg),
        {},
        utc(2026, 11, 18, 15, 32),
        source_url(cfg, crude),
    )
    for v in rows:
        validator("eia_weekly_value").validate(v.to_contract())


def test_contract_rejects_key_in_url_and_first_without_release() -> None:
    v = validator("eia_weekly_value")
    ok = {
        "series_id": "PET.WCESTUS1.W",
        "period_end": "2026-11-13",
        "value": "431165",
        "unit": "thousand_barrels",
        "vintage": "first",
        "released_at": "2026-11-18T15:30:00Z",
        "retrieved_at": "2026-11-18T15:32:00Z",
        "source_url": "https://api.eia.gov/v2/seriesid/PET.WCESTUS1.W",
    }
    v.validate(ok)
    assert not v.is_valid({**ok, "source_url": ok["source_url"] + "?api_key=x"})
    assert not v.is_valid({**ok, "released_at": None})
    assert not v.is_valid({**ok, "value": 431165.0})
    assert utc_z(utc(2026, 1, 1)) == "2026-01-01T00:00:00Z"
