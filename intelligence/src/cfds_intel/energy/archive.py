"""Fechas de publicación del WPSR desde agosto de 2011 (ADR 0021 §3.2).

Lee `config/eia/wpsr_archive_index.txt`, la copia del índice de informes viejos de la EIA que
leyó un agente con el navegador una sola vez (el `robots.txt` excluye esa página para robots).
El índice da la **fecha**, no la hora:

- fecha = día normal (fin de semana de datos + 5 días, un miércoles) → 10:30 ET
  (`archive_date_standard`);
- cualquier otra fecha (feriado, atraso) → 23:59:59 ET de ese día, del lado seguro
  (`archive_date_end_of_day`).

Una línea que no cierra (semana que no termina en viernes, publicación antes del fin de la
semana o más de 21 días después, semana repetida) rechaza todo: no se adivina.
"""

from datetime import date, datetime, time, timedelta
from itertools import pairwise

from cfds_intel.energy.config import EiaConfig
from cfds_intel.energy.schedule import Release, ScheduleError, eastern, standard_day

END_OF_DAY = time(23, 59, 59)
MAX_LAG_DAYS = 21
MONTHS = {
    m: i + 1
    for i, m in enumerate(
        (
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        )
    )
}


def parse_line(line: str) -> tuple[date, date]:
    """'2023|November|15|3' → (publicación 2023-11-15, fin de semana 2023-11-03)."""
    parts = line.split("|")
    if len(parts) != 4 or parts[1] not in MONTHS:
        raise ScheduleError(f"línea rara del índice: {line!r}")
    try:
        year, month = int(parts[0]), MONTHS[parts[1]]
        released = date(year, month, int(parts[2]))
        if "/" in parts[3]:
            m, d = (int(x) for x in parts[3].split("/"))
            end = date(year - 1 if m > month else year, m, d)
        else:
            end = date(year, month, int(parts[3]))
    except ValueError as e:
        raise ScheduleError(f"fecha inválida en el índice: {line!r}") from e
    if end.weekday() != 4:
        raise ScheduleError(f"{line!r}: la semana termina el {end}, que no es viernes")
    lag = (released - end).days
    if not 0 < lag <= MAX_LAG_DAYS:
        raise ScheduleError(f"{line!r}: publicado {lag} días después del fin de la semana")
    return released, end


def read_at_of(text: str) -> datetime:
    """La hora de la lectura de la página, de la línea `# read_at=<UTC>` del archivo."""
    for line in text.splitlines():
        if line.startswith("# read_at="):
            t = datetime.fromisoformat(line.removeprefix("# read_at=").strip())
            if t.tzinfo is None:
                raise ScheduleError("read_at tiene que tener zona horaria")
            return t
    raise ScheduleError("el índice no dice cuándo se leyó (# read_at=...)")


def archive_releases(cfg: EiaConfig, text: str) -> list[Release]:
    """Filas `eia_release.v1` del índice. `published_at` es cuándo se leyó la página (desde
    cuándo se sabe), de la línea `# read_at=`."""
    read_at = read_at_of(text)
    rule = cfg.reports["wpsr"]
    if rule.archive_url is None:
        raise ScheduleError("reports.wpsr.archive_url falta en config/eia.toml")
    out: list[Release] = []
    seen: set[date] = set()
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        released, end = parse_line(line)
        if end in seen:
            raise ScheduleError(f"la semana del {end} aparece dos veces en el índice")
        seen.add(end)
        if released == standard_day(rule, end):
            at, name = eastern(released, rule.release_time, cfg.tz), "archive_date_standard"
        else:
            at, name = eastern(released, END_OF_DAY, cfg.tz), "archive_date_end_of_day"
        if at > read_at:
            raise ScheduleError(f"el índice dice que la semana del {end} salió después de leerlo")
        out.append(Release("wpsr", end, "scheduled", at, read_at, name, rule.archive_url))
    out.sort(key=lambda r: r.period_end)
    for a, b in pairwise(out):
        if b.period_end - a.period_end != timedelta(weeks=1):
            raise ScheduleError(
                f"falta una semana en el índice entre {a.period_end} y {b.period_end}"
            )
    return out
