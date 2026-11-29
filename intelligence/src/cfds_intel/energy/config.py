"""Configuración de la ingesta de la EIA (`config/eia.toml`, ADR 0021). Se valida al cargar."""

import re
import tomllib
from dataclasses import dataclass
from datetime import time
from zoneinfo import ZoneInfo

REPORTS = ("wpsr", "wngsr")
UNITS = ("thousand_barrels", "thousand_barrels_per_day", "percent", "bcf")
SERIES_ID = re.compile(r"^(PET|NG)\.[A-Z0-9_]{1,40}\.W$")


class EiaConfigError(ValueError):
    """`config/eia.toml` no cumple las reglas: no se corre nada."""


@dataclass(frozen=True)
class Series:
    id: str
    report: str
    unit: str
    title: str


@dataclass(frozen=True)
class ReportRule:
    """Hora normal de un informe y sus páginas oficiales."""

    report: str
    schedule_url: str
    release_weekday: int
    days_after_period: int
    release_time: time
    archive_url: str | None = None
    release_page_url: str | None = None


@dataclass(frozen=True)
class EiaConfig:
    base_url: str
    user_agent: str
    timeout_secs: int
    min_interval_secs: float
    max_rows: int
    tz: ZoneInfo
    horizon_weeks: int
    first_read_delay_minutes: int
    retry_minutes: tuple[int, ...]
    cron_period_minutes: int
    reports: dict[str, ReportRule]
    series: tuple[Series, ...]

    def series_of(self, report: str) -> list[Series]:
        return [s for s in self.series if s.report == report]


def _pos_int(v: object, name: str) -> int:
    if not (isinstance(v, int) and not isinstance(v, bool) and v > 0):
        raise EiaConfigError(f"{name} tiene que ser un entero > 0")
    return v


def _https(v: object, name: str, host: str) -> str:
    if not (isinstance(v, str) and v.startswith(f"https://{host}/")):
        raise EiaConfigError(f"{name} tiene que ser https://{host}/...")
    return v


def load_config(text: str) -> EiaConfig:
    raw = tomllib.loads(text)
    api = raw.get("api", {})
    base = _https(api.get("base_url"), "api.base_url", "api.eia.gov")
    if not base.endswith("/"):
        raise EiaConfigError("api.base_url tiene que terminar en /")
    ua = api.get("user_agent")
    if not (isinstance(ua, str) and ua.strip()):
        raise EiaConfigError("api.user_agent tiene que ser un texto")
    interval = api.get("min_interval_secs")
    if not (isinstance(interval, int | float) and not isinstance(interval, bool) and interval >= 1):
        raise EiaConfigError("api.min_interval_secs tiene que ser ≥ 1 (ADR 0021 §4.2)")
    sched = raw.get("schedule", {})
    try:
        tz = ZoneInfo(str(sched.get("timezone")))
    except (ValueError, KeyError) as e:
        raise EiaConfigError(f"schedule.timezone inválida: {e}") from e
    retries = sched.get("retry_minutes")
    if not (
        isinstance(retries, list)
        and retries
        and all(isinstance(m, int) and not isinstance(m, bool) and m > 0 for m in retries)
        and retries == sorted(set(retries))
    ):
        raise EiaConfigError("schedule.retry_minutes tiene que ser una lista creciente de enteros")
    first_delay = sched.get("first_read_delay_minutes")
    if not (
        isinstance(first_delay, int) and not isinstance(first_delay, bool) and first_delay >= 1
    ):
        raise EiaConfigError("schedule.first_read_delay_minutes tiene que ser ≥ 1")

    reports: dict[str, ReportRule] = {}
    raw_reports = raw.get("reports", {})
    if sorted(raw_reports) != sorted(REPORTS):
        raise EiaConfigError(f"reports tiene que tener exactamente {REPORTS}")
    for name in REPORTS:
        r = raw_reports[name]
        host = "www.eia.gov" if name == "wpsr" else "ir.eia.gov"
        wd = r.get("release_weekday")
        if not (isinstance(wd, int) and not isinstance(wd, bool) and 0 <= wd <= 6):
            raise EiaConfigError(f"reports.{name}.release_weekday tiene que estar entre 0 y 6")
        days = _pos_int(r.get("days_after_period"), f"reports.{name}.days_after_period")
        if (4 + days) % 7 != wd:
            raise EiaConfigError(
                f"reports.{name}: viernes + {days} días no cae en el día {wd} de la semana"
            )
        try:
            at = time.fromisoformat(str(r.get("release_time")))
        except ValueError as e:
            raise EiaConfigError(f"reports.{name}.release_time inválida: {e}") from e
        reports[name] = ReportRule(
            name,
            _https(r.get("schedule_url"), f"reports.{name}.schedule_url", host),
            wd,
            days,
            at,
            _https(r["archive_url"], f"reports.{name}.archive_url", host)
            if "archive_url" in r
            else None,
            _https(r["release_page_url"], f"reports.{name}.release_page_url", host)
            if "release_page_url" in r
            else None,
        )

    series: list[Series] = []
    for s in raw.get("series", []):
        sid, rep, unit, title = s.get("id"), s.get("report"), s.get("unit"), s.get("title")
        if not (isinstance(sid, str) and SERIES_ID.match(sid)):
            raise EiaConfigError(f"series.id inválido: {sid!r}")
        if rep not in REPORTS:
            raise EiaConfigError(f"{sid}: report tiene que ser uno de {REPORTS}")
        if unit not in UNITS:
            raise EiaConfigError(f"{sid}: unit tiene que ser una de {UNITS}")
        if not (isinstance(title, str) and title.strip()):
            raise EiaConfigError(f"{sid}: falta title")
        series.append(Series(sid, rep, unit, title))
    if not series:
        raise EiaConfigError("no hay series")
    if len({s.id for s in series}) != len(series):
        raise EiaConfigError("series repetidas")

    return EiaConfig(
        base_url=base,
        user_agent=ua,
        timeout_secs=_pos_int(api.get("timeout_secs"), "api.timeout_secs"),
        min_interval_secs=float(interval),
        max_rows=_pos_int(api.get("max_rows"), "api.max_rows"),
        tz=tz,
        horizon_weeks=_pos_int(sched.get("horizon_weeks"), "schedule.horizon_weeks"),
        first_read_delay_minutes=first_delay,
        retry_minutes=tuple(retries),
        cron_period_minutes=_pos_int(
            sched.get("cron_period_minutes"), "schedule.cron_period_minutes"
        ),
        reports=reports,
        series=tuple(series),
    )
