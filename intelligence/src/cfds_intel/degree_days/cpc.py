"""Grados-día diarios ponderados por población de NOAA CPC (ADR 0027, #1128).

Formato leído el 01-12-2026 (texto con `|`):

```text
Product: Daily Heating Degree Days
Regions: CPC::Regions::CensusDivisions
Weights: Population
Region|20260101|20260102|...
1|41|47|...
...
CONUS|29|28|...
```
Las normales (`climatology/<período>/`) tienen el mismo formato con columnas `MMDD` (366, con
`0229`). Un valor que no sea un decimal ≥ 0, una región o fecha repetida, o una cabecera distinta
hacen fallar el archivo entero: no se guarda nada a medias ni se inventa un valor.

Anti look-ahead (§5b): `available_at` = hora en que terminó nuestra lectura. Un día que todavía no
terminó en todo EE. UU. (08:00 UTC del día siguiente) es un error de la respuesta.
"""

import time
import tomllib
import urllib.request
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime, timedelta
from datetime import time as dtime
from decimal import Decimal, InvalidOperation

import psycopg

from cfds_intel.utc import utc_z

Opener = Callable[[urllib.request.Request, int], bytes]
Log = Callable[[str], None]

#: Archivo de NOAA de cada tipo de grado-día.
KINDS = {"hdd": "Heating", "cdd": "Cooling"}
PRODUCTS = {"hdd": "Daily Heating Degree Days", "cdd": "Daily Cooling Degree Days"}
#: Un día local de EE. UU. contiguo termina, a más tardar, a esta hora UTC del día siguiente.
DAY_END_UTC = dtime(8, 0)


class DegreeDaysError(ValueError):
    """Configuración o respuesta que no cumple las reglas: no se guarda nada."""


@dataclass(frozen=True)
class SourceConfig:
    enabled: bool
    base_url: str
    weights: str
    normals: str
    user_agent: str
    timeout_secs: int
    min_interval_secs: float
    regions: tuple[str, ...]


@dataclass(frozen=True)
class DegreeDaysConfig:
    source: SourceConfig
    start_year: int
    days_back: int


def _int(v: object, what: str, lo: int, hi: int) -> int:
    if isinstance(v, bool) or not isinstance(v, int) or not lo <= v <= hi:
        raise DegreeDaysError(f"{what} tiene que ser un entero entre {lo} y {hi}")
    return v


def load_config(text: str) -> DegreeDaysConfig:
    raw = tomllib.loads(text)
    src, load = raw.get("source", {}), raw.get("load", {})
    enabled = src.get("enabled")
    if not isinstance(enabled, bool):
        raise DegreeDaysError("source.enabled tiene que ser true o false")
    url = src.get("base_url")
    if not (isinstance(url, str) and url.startswith("https://ftp.cpc.ncep.noaa.gov/")):
        raise DegreeDaysError("source.base_url tiene que ser https://ftp.cpc.ncep.noaa.gov/...")
    if src.get("weights") != "Population":
        raise DegreeDaysError('source.weights: solo "Population" (ADR 0027)')
    normals = src.get("normals")
    if not (isinstance(normals, str) and len(normals) == 9 and normals[4] == "-"):
        raise DegreeDaysError('source.normals tiene que ser "AAAA-AAAA"')
    ua = src.get("user_agent")
    if not (isinstance(ua, str) and ua.strip()):
        raise DegreeDaysError("source.user_agent tiene que ser un texto")
    pause = src.get("min_interval_secs")
    if isinstance(pause, bool) or not isinstance(pause, int | float) or pause < 0:
        raise DegreeDaysError("source.min_interval_secs tiene que ser ≥ 0")
    regions = src.get("regions")
    valid = {"CONUS", *(str(i) for i in range(1, 10))}
    if (
        not isinstance(regions, list)
        or not regions
        or len(set(regions)) != len(regions)
        or not set(regions) <= valid
    ):
        raise DegreeDaysError("source.regions: lista sin repetidos de CONUS y 1 a 9")
    return DegreeDaysConfig(
        SourceConfig(
            enabled,
            url.rstrip("/"),
            "population",
            normals,
            ua,
            _int(src.get("timeout_secs"), "source.timeout_secs", 1, 600),
            float(pause),
            tuple(regions),
        ),
        _int(load.get("start_year"), "load.start_year", 1981, 2100),
        _int(load.get("days_back"), "load.days_back", 1, 366),
    )


def year_url(cfg: SourceConfig, year: int, kind: str) -> str:
    return f"{cfg.base_url}/{year}/Population.{KINDS[kind]}.txt"


def normals_url(cfg: SourceConfig, kind: str) -> str:
    return f"{cfg.base_url}/climatology/{cfg.normals}/Population.{KINDS[kind]}.txt"


def _value(cell: str, where: str) -> Decimal:
    try:
        v = Decimal(cell.strip())
    except InvalidOperation as e:
        raise DegreeDaysError(f"{where}: {cell!r} no es un número") from e
    if not v.is_finite() or v < 0 or v > 999:
        raise DegreeDaysError(f"{where}: {cell!r} fuera de rango")
    return v


def parse_table(
    text: str, kind: str, regions: Sequence[str]
) -> tuple[list[str], dict[str, list[Decimal]]]:
    """Columnas (fechas `AAAAMMDD` o `MMDD`) y valores por región pedida."""
    if text.lstrip().startswith("<"):
        raise DegreeDaysError("NOAA no devolvió el texto (¿página HTML?): se frena")
    lines = [ln.strip() for ln in text.splitlines() if ln.strip()]
    if len(lines) < 5:
        raise DegreeDaysError("archivo demasiado corto")
    meta = dict(ln.split(":", 1) for ln in lines[:3] if ":" in ln)
    if meta.get("Product", "").strip() != PRODUCTS[kind]:
        raise DegreeDaysError(f"producto inesperado: {meta.get('Product')!r}")
    if meta.get("Weights", "").strip() != "Population":
        raise DegreeDaysError(f"ponderación inesperada: {meta.get('Weights')!r}")
    if "CensusDivisions" not in meta.get("Regions", ""):
        raise DegreeDaysError(f"regiones inesperadas: {meta.get('Regions')!r}")
    head = lines[3].split("|")
    if head[0] != "Region" or len(head) < 2:
        raise DegreeDaysError(f"encabezado inesperado: {lines[3][:40]!r}")
    cols = head[1:]
    if len(set(cols)) != len(cols):
        raise DegreeDaysError("columnas repetidas")
    out: dict[str, list[Decimal]] = {}
    for ln in lines[4:]:
        cells = ln.split("|")
        region = cells[0]
        if region in out:
            raise DegreeDaysError(f"región repetida: {region!r}")
        if region not in regions:
            out[region] = []
            continue
        if len(cells) != len(head):
            raise DegreeDaysError(f"{region}: {len(cells)} celdas en vez de {len(head)}")
        out[region] = [_value(c, f"{region} {col}") for c, col in zip(cells[1:], cols, strict=True)]
    missing = [r for r in regions if r not in out]
    if missing:
        raise DegreeDaysError(f"faltan regiones: {missing}")
    return cols, {r: out[r] for r in regions}


def parse_normals(text: str, kind: str, regions: Sequence[str]) -> dict[tuple[str, str], Decimal]:
    cols, values = parse_table(text, kind, regions)
    if len(cols) != 366 or any(len(c) != 4 or not c.isdigit() for c in cols) or "0229" not in cols:
        raise DegreeDaysError("las normales tienen que tener 366 columnas MMDD, con 0229")
    return {(r, c): v for r, vs in values.items() for c, v in zip(cols, vs, strict=True)}


def day_end(d: date) -> datetime:
    """Desde cuándo el día `d` terminó en todo EE. UU. contiguo."""
    return datetime.combine(d + timedelta(days=1), DAY_END_UTC, UTC)


@dataclass(frozen=True)
class DegreeDay:
    """Una fila de `degree_days` (contrato `degree_day.v1`)."""

    region: str
    kind: str
    date: date
    value: Decimal
    normal: Decimal
    normals_period: str
    available_at: datetime
    weights: str = "population"

    def to_contract(self) -> dict[str, str]:
        return {
            "region": self.region,
            "kind": self.kind,
            "weights": self.weights,
            "date": self.date.isoformat(),
            "value": str(self.value),
            "normal": str(self.normal),
            "normals_period": self.normals_period,
            "available_at": utc_z(self.available_at),
        }


def parse_year(
    text: str,
    kind: str,
    year: int,
    cfg: SourceConfig,
    normals: dict[tuple[str, str], Decimal],
    available_at: datetime,
) -> list[DegreeDay]:
    cols, values = parse_table(text, kind, cfg.regions)
    days: list[date] = []
    for c in cols:
        try:
            d = datetime.strptime(c, "%Y%m%d").date()
        except ValueError as e:
            raise DegreeDaysError(f"fecha inválida: {c!r}") from e
        if d.year != year:
            raise DegreeDaysError(f"{c} no es del año {year}")
        if day_end(d) > available_at:
            raise DegreeDaysError(f"día que todavía no terminó: {d}")
        days.append(d)
    out = []
    for r, vs in values.items():
        for d, v in zip(days, vs, strict=True):
            normal = normals.get((r, d.strftime("%m%d")))
            if normal is None:
                raise DegreeDaysError(f"sin normal para {r} {d:%m%d}")
            out.append(DegreeDay(r, kind, d, v, normal, cfg.normals, available_at))
    return out


Key = tuple[str, str, date]


def plan(
    rows: Iterable[DegreeDay], latest: dict[Key, Decimal], since: date
) -> tuple[list[DegreeDay], int]:
    """Las filas nuevas o cambiadas desde `since` y cuántas ya estaban iguales."""
    todo, same = [], 0
    for r in rows:
        if r.date < since:
            continue
        if latest.get((r.region, r.kind, r.date)) == r.value:
            same += 1
            continue
        todo.append(r)
    return todo, same


def latest_values(conn: psycopg.Connection, since: date) -> dict[Key, Decimal]:
    rows = conn.execute(
        """
        SELECT DISTINCT ON (region, kind, date) region, kind, date, value
        FROM degree_days
        WHERE weights = 'population' AND date >= %s
        ORDER BY region, kind, date, available_at DESC
        """,
        (since,),
    ).fetchall()
    return {(r, k, d): Decimal(v) for r, k, d, v in rows}


def insert_rows(conn: psycopg.Connection, rows: Sequence[DegreeDay]) -> int:
    """Todo o nada: una transacción por lote."""
    if not rows:
        return 0
    n = 0
    with conn.transaction(), conn.cursor() as cur:
        for r in rows:
            cur.execute(
                """
                INSERT INTO degree_days
                    (region, kind, weights, date, value, normal, normals_period, available_at)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT degree_days_key DO NOTHING
                """,
                (
                    r.region,
                    r.kind,
                    r.weights,
                    r.date,
                    r.value,
                    r.normal,
                    r.normals_period,
                    r.available_at,
                ),
            )
            n += cur.rowcount
    return n


def request(cfg: SourceConfig, url: str) -> urllib.request.Request:
    return urllib.request.Request(  # noqa: S310 (https, validado en load_config)
        url, headers={"User-Agent": cfg.user_agent, "Accept": "text/plain"}
    )


@dataclass
class Report:
    files: int = 0
    rows: int = 0
    same: int = 0
    saved: int = 0


def run(
    cfg: DegreeDaysConfig,
    opener: Opener,
    conn: psycopg.Connection,
    now: Callable[[], datetime],
    *,
    backfill: bool,
    sleep: Callable[[float], None] = time.sleep,
) -> Report:
    """Normales y años, todo leído antes de guardar; una transacción al final.

    Cualquier error de un archivo frena la corrida entera (no se guarda nada a medias)."""
    src = cfg.source
    today = now().date()
    since = date(cfg.start_year, 1, 1) if backfill else today - timedelta(days=cfg.days_back)
    years = range(since.year, today.year + 1)
    rep = Report()
    first = True

    def get(url: str) -> str:
        nonlocal first
        if not first:
            sleep(src.min_interval_secs)
        first = False
        rep.files += 1
        return opener(request(src, url), src.timeout_secs).decode("utf-8")

    rows: list[DegreeDay] = []
    for kind in KINDS:
        normals = parse_normals(get(normals_url(src, kind)), kind, src.regions)
        for y in years:
            body = get(year_url(src, y, kind))
            rows += parse_year(body, kind, y, src, normals, now())
    rep.rows = len(rows)
    todo, rep.same = plan(rows, latest_values(conn, since), since)
    rep.saved = insert_rows(conn, todo)
    return rep
