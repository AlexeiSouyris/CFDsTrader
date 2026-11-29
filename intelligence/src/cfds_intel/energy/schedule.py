"""Calendario de publicaciones del WPSR y del WNGSR (ADR 0021 §3.1).

Las páginas oficiales dicen la hora normal (WPSR miércoles 10:30 ET, WNGSR jueves 10:30 ET) y
listan las excepciones (feriados). Toda hora del Este pasa a UTC con `America/New_York`, nunca
con un desfase fijo: 10:30 ET es 15:30 UTC en invierno y 14:30 UTC en verano.

Las filas son de solo agregar: si una lectura nueva del calendario da otra hora para la misma
semana, es una fila `rescheduled` (la anterior queda). Ver `plan_releases`.
"""

import re
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime, time, timedelta
from html.parser import HTMLParser
from zoneinfo import ZoneInfo

from cfds_intel.energy.config import EiaConfig, ReportRule

FRIDAY = 4
#: Hora de las publicaciones fuera de calendario del WNGSR (Revision Policy, ADR 0021).
OUT_OF_CYCLE_TIME = time(14, 0)


class ScheduleError(ValueError):
    """Calendario que no se puede leer sin adivinar: no se guarda nada."""


@dataclass(frozen=True)
class Release:
    """Un documento de `eia_release.v1`."""

    report: str
    period_end: date
    status: str
    scheduled_at: datetime
    published_at: datetime
    time_rule: str
    source_url: str

    def to_contract(self) -> dict[str, str]:
        return {
            "report": self.report,
            "period_end": self.period_end.isoformat(),
            "status": self.status,
            "scheduled_at": utc_z(self.scheduled_at),
            "published_at": utc_z(self.published_at),
            "time_rule": self.time_rule,
            "source_url": self.source_url,
        }


def utc_z(t: datetime) -> str:
    return t.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def eastern(day: date, at: time, tz: ZoneInfo) -> datetime:
    """Una hora del Este (con su horario de verano, según la fecha) en UTC."""
    return datetime.combine(day, at, tz).astimezone(UTC)


def check_friday(d: date) -> date:
    if d.weekday() != FRIDAY:
        raise ScheduleError(f"{d} no es viernes: las semanas de la EIA terminan el viernes")
    return d


def standard_day(rule: ReportRule, period_end: date) -> date:
    return check_friday(period_end) + timedelta(days=rule.days_after_period)


def standard_release(rule: ReportRule, period_end: date, tz: ZoneInfo) -> datetime:
    """La hora normal de la publicación de la semana que termina en `period_end`, en UTC."""
    return eastern(standard_day(rule, period_end), rule.release_time, tz)


# --- Páginas de calendario -------------------------------------------------------------------


class _Table(HTMLParser):
    """Filas de las tablas de una página: lista de celdas (texto plano) por fila."""

    def __init__(self) -> None:
        super().__init__()
        self.rows: list[list[str]] = []
        self._row: list[str] | None = None
        self._cell: list[str] | None = None

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag == "tr":
            self._row = []
        elif tag in ("td", "th") and self._row is not None:
            self._cell = []

    def handle_endtag(self, tag: str) -> None:
        if tag in ("td", "th") and self._row is not None and self._cell is not None:
            self._row.append(" ".join("".join(self._cell).split()))
            self._cell = None
        elif tag == "tr" and self._row is not None:
            self.rows.append(self._row)
            self._row = None

    def handle_data(self, data: str) -> None:
        if self._cell is not None:
            self._cell.append(data)


def table_rows(html: str) -> list[list[str]]:
    p = _Table()
    p.feed(html)
    return p.rows


_UPDATED = re.compile(r"\s*-?\s*\(updated\)\s*$", re.IGNORECASE)


def parse_us_date(text: str) -> date:
    """'January 8, 2025' (con o sin ' - (Updated)') → fecha."""
    clean = _UPDATED.sub("", text).strip()
    try:
        return datetime.strptime(clean, "%B %d, %Y").date()
    except ValueError as e:
        raise ScheduleError(f"fecha inválida {text!r}") from e


def parse_et_time(text: str) -> time:
    """'12:00 p.m.' / '10:30 a.m.' → hora."""
    m = re.fullmatch(r"(\d{1,2}):(\d{2})\s*([ap])\.?m\.?", text.strip().lower())
    if not m:
        raise ScheduleError(f"hora inválida {text!r}")
    hour, minute = int(m.group(1)), int(m.group(2))
    if not (1 <= hour <= 12 and minute < 60):
        raise ScheduleError(f"hora inválida {text!r}")
    hour = hour % 12 + (12 if m.group(3) == "p" else 0)
    return time(hour, minute)


@dataclass(frozen=True)
class AltRelease:
    """Una excepción del calendario: la semana y su hora del Este."""

    period_end: date
    day: date
    at: time


def parse_wpsr_schedule(html: str) -> list[AltRelease]:
    """Página de calendario del WPSR: columnas 'Data for the week ending', 'Alternate release
    date', 'Release day', 'Release time', 'Holiday'."""
    rows = table_rows(html)
    header = next((r for r in rows if r and r[0].startswith("Data for the week ending")), None)
    if header is None or header[1:4] != ["Alternate release date", "Release day", "Release time"]:
        raise ScheduleError(f"encabezado inesperado del calendario del WPSR: {header!r}")
    out: list[AltRelease] = []
    for r in rows[rows.index(header) + 1 :]:
        if len(r) != len(header):
            raise ScheduleError(f"fila rara del calendario del WPSR: {r!r}")
        period_end = check_friday(parse_us_date(r[0]))
        day = parse_us_date(r[1])
        _check_weekday(day, r[2])
        out.append(AltRelease(period_end, day, parse_et_time(r[3])))
    return _unique(out)


def parse_wngsr_schedule(html: str, rule: ReportRule) -> list[AltRelease]:
    """Página de calendario del WNGSR: solo 'Alternate release date', 'Release day', 'Release
    time', 'Holiday', sin la semana. La semana es la del jueves normal cercano (de 4 días antes
    a 3 después de la fecha); si hay dos posibles, la que no tome otra fila de la página. Si sigue
    ambiguo, falla."""
    rows = table_rows(html)
    header = next((r for r in rows if r and r[0] == "Alternate release date"), None)
    if header is None or header[1:3] != ["Release day", "Release time"]:
        raise ScheduleError(f"encabezado inesperado del calendario del WNGSR: {header!r}")
    parsed: list[tuple[date, time, list[date]]] = []
    for r in rows[rows.index(header) + 1 :]:
        if len(r) != len(header):
            raise ScheduleError(f"fila rara del calendario del WNGSR: {r!r}")
        day = parse_us_date(r[0])
        _check_weekday(day, r[1])
        candidates = [
            day + timedelta(days=k) - timedelta(days=rule.days_after_period)
            for k in range(-4, 4)
            if (day + timedelta(days=k)).weekday() == rule.release_weekday
        ]
        parsed.append((day, parse_et_time(r[2]), candidates))
    taken = {c[0] for _, _, c in parsed if len(c) == 1}
    out: list[AltRelease] = []
    for day, at, cands in parsed:
        options = cands if len(cands) == 1 else [c for c in cands if c not in taken]
        if len(options) != 1:
            raise ScheduleError(f"no se sabe a qué semana corresponde la publicación del {day}")
        out.append(AltRelease(check_friday(options[0]), day, at))
    return _unique(out)


def _check_weekday(day: date, name: str) -> None:
    if day.strftime("%A") != name.strip():
        raise ScheduleError(f"{day} no es {name!r}")


def _unique(items: list[AltRelease]) -> list[AltRelease]:
    weeks = [e.period_end for e in items]
    if len(set(weeks)) != len(weeks):
        raise ScheduleError("una semana con dos excepciones en la misma página")
    return sorted(items, key=lambda e: e.period_end)


_HEADER = re.compile(
    r"for week ending\s+(?P<week>[A-Z][a-z]+ \d{1,2}, \d{4}).*?Released:\s*(?P<day>[A-Z][a-z]+ "
    r"\d{1,2}, \d{4})\s+at\s+(?P<time>\d{1,2}:\d{2}\s*[ap]\.m\.)",
    re.DOTALL,
)


def parse_release_header(html: str) -> tuple[date, date, time]:
    """Cabecera de la página del WNGSR: 'for week ending <fecha> | Released: <fecha> at <hora>'."""
    text = " ".join(re.sub(r"<[^>]+>", " ", html).replace("&nbsp;", " ").split())
    m = _HEADER.search(text)
    if not m:
        raise ScheduleError("la página del informe no trae 'for week ending ... Released: ...'")
    return (
        check_friday(parse_us_date(m.group("week"))),
        parse_us_date(m.group("day")),
        parse_et_time(m.group("time")),
    )


# --- Filas del calendario --------------------------------------------------------------------


def fridays(start: date, end: date) -> list[date]:
    first = start + timedelta(days=(FRIDAY - start.weekday()) % 7)
    return [first + timedelta(weeks=k) for k in range((end - first).days // 7 + 1)]


def effective(releases: Iterable[Release], as_of: datetime) -> dict[tuple[str, date], Release]:
    """La publicación normal vigente de cada (informe, semana) conocida a `as_of`: la última
    fila no `out_of_cycle` con `published_at ≤ as_of`."""
    best: dict[tuple[str, date], Release] = {}
    for r in releases:
        if r.status == "out_of_cycle" or r.published_at > as_of:
            continue
        key = (r.report, r.period_end)
        if key not in best or r.published_at >= best[key].published_at:
            best[key] = r
    return best


def plan_releases(
    cfg: EiaConfig,
    report: str,
    exceptions: Sequence[AltRelease],
    known: Sequence[Release],
    seen_at: datetime,
) -> list[Release]:
    """Filas nuevas tras leer la página de calendario de `report` en `seen_at`.

    Cubre las semanas de la anterior a `seen_at` hasta `horizon_weeks` hacia adelante. Una semana
    sin fila recibe `scheduled`; una con otra hora, `rescheduled`; una igual, nada. Las semanas
    cuya publicación ya pasó no se tocan (lo que pasó, pasó: la hora vieja queda como estaba).
    """
    rule = cfg.reports[report]
    by_week = {e.period_end: e for e in exceptions}
    current = effective([r for r in known if r.report == report], seen_at)
    today = seen_at.astimezone(cfg.tz).date()
    out: list[Release] = []
    for week in fridays(today - timedelta(days=13), today + timedelta(weeks=cfg.horizon_weeks)):
        exc = by_week.get(week)
        if exc is not None:
            at, rule_name = eastern(exc.day, exc.at, cfg.tz), "schedule_page"
        else:
            at, rule_name = standard_release(rule, week, cfg.tz), "schedule_standard"
        prev = current.get((report, week))
        if prev is not None and (prev.scheduled_at == at or prev.scheduled_at <= seen_at):
            continue
        # Una semana que recién vemos y ya salió queda `scheduled` con `published_at = seen_at`:
        # no se inventa que se sabía antes.
        status = "scheduled" if prev is None else "rescheduled"
        out.append(Release(report, week, status, at, seen_at, rule_name, rule.schedule_url))
    return out


def out_of_cycle_release(
    cfg: EiaConfig,
    report: str,
    header: tuple[date, date, time],
    known: Sequence[Release],
    seen_at: datetime,
) -> Release | None:
    """La página del informe dice que salió a una hora que no es la de su calendario: es una
    publicación fuera de calendario (por ejemplo, una revisión del WNGSR de ≥ 10 Bcf a las
    2:00 p.m. ET). `None` si coincide con la publicación normal o ya está guardada."""
    rule = cfg.reports[report]
    if rule.release_page_url is None:
        raise ScheduleError(f"{report} no tiene release_page_url")
    week, day, at = header
    released = eastern(day, at, cfg.tz)
    if released > seen_at:
        raise ScheduleError(f"la página dice que salió {utc_z(released)}, después de leerla")
    normal = effective([r for r in known if r.report == report], seen_at).get((report, week))
    if normal is not None and normal.scheduled_at == released:
        return None
    if any(
        r.report == report and r.status == "out_of_cycle" and r.scheduled_at == released
        for r in known
    ):
        return None
    if normal is None:
        raise ScheduleError(
            f"{report} {week}: la página del informe no coincide con ninguna fila del calendario"
        )
    return Release(
        report, week, "out_of_cycle", released, seen_at, "release_page", rule.release_page_url
    )
