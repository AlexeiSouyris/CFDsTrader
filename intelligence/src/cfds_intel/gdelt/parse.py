"""Lectura de los archivos de GDELT 2.0: listas de lotes, Events y GKG 2.1 (ADR 0020 §2 y §3).

Funciones puras: misma entrada, misma salida. Los archivos son texto separado por tabuladores,
sin encabezado ni comillas (Event Codebook V2.0, GKG Codebook V2.1).

Nunca se leen las columnas con nombres de personas (`Actor1Name`, `Actor2Name`, `V1PERSONS`,
`V2ENHANCEDPERSONS`, `V2.1ALLNAMES`), las citas (`V2.1QUOTATIONS`) ni los autores
(`<PAGE_AUTHORS>`): no hay ningún camino por el que lleguen a una fila (ADR 0020 §2.3).
"""

import html
import io
import re
import zipfile
from collections.abc import Iterator
from dataclasses import dataclass
from datetime import UTC, date, datetime
from decimal import Decimal, InvalidOperation

from cfds_intel.gdelt.config import GdeltConfig

FILE_KINDS = ("export", "gkg")
_SUFFIX = {"export": "export.CSV.zip", "gkg": "gkg.csv.zip"}
_NAME = re.compile(r"^(\d{14})\.(export\.CSV|gkg\.csv)\.zip$")
_LISTING_LINE = re.compile(r"^(\d+) ([0-9a-f]{32}) https?://\S+/(\S+)$")
_TITLE = re.compile(r"<PAGE_TITLE>(.*?)</PAGE_TITLE>", re.DOTALL)
_RECORD_ID = re.compile(r"^(\d{14})-(T?)\d+$")
_FIPS = re.compile(r"^[A-Z]{2}$")
_CAMEO = re.compile(r"^\d{2,4}$")
_ACTOR_CODE = re.compile(r"^[A-Z0-9]{2,5}$")

# Columnas de Events 2.0 (61 en total). Solo las que se guardan o se filtran.
EV_COLS = 61
EV_ID, EV_SQLDATE = 0, 1
EV_A1_COUNTRY, EV_A1_TYPE1 = 7, 12
EV_A2_COUNTRY, EV_A2_TYPE1 = 17, 22
EV_IS_ROOT, EV_CODE, EV_BASE, EV_ROOT, EV_QUAD, EV_GOLDSTEIN = 25, 26, 27, 28, 29, 30
EV_MENTIONS, EV_SOURCES, EV_ARTICLES, EV_TONE = 31, 32, 33, 34
EV_ACTION_COUNTRY, EV_DATEADDED, EV_URL = 53, 59, 60

# Columnas del GKG 2.1 (27 en total).
GKG_COLS = 27
GKG_ID, GKG_DATE, GKG_DOMAIN, GKG_URL, GKG_THEMES = 0, 1, 3, 4, 7
GKG_LOCATIONS, GKG_TONE, GKG_EXTRAS = 10, 15, 26


class BatchMismatchError(ValueError):
    """La hora de una fila no coincide con la del lote: el lote entero falla (ADR 0020 §3.1)."""


class UnreadableFileError(ValueError):
    """El archivo no es un zip con un solo CSV legible."""


def parse_stamp(text: str) -> datetime:
    """`AAAAMMDDHHMMSS` en UTC."""
    return datetime.strptime(text, "%Y%m%d%H%M%S").replace(tzinfo=UTC)


def is_batch_time(ts: datetime) -> bool:
    return ts.minute % 15 == 0 and ts.second == 0 and ts.microsecond == 0


def file_name(batch_at: datetime, kind: str) -> str:
    return f"{batch_at:%Y%m%d%H%M%S}.{_SUFFIX[kind]}"


@dataclass(frozen=True)
class ListedFile:
    """Una línea de `lastupdate.txt` o `masterfilelist.txt`: tamaño, MD5 y lote."""

    batch_at: datetime
    kind: str
    size: int
    md5: str


def parse_listing(text: str) -> list[ListedFile]:
    """Las líneas de Events y GKG de una lista. Ignora `mentions`, las traducidas y las líneas
    rotas (la primera de un pedido parcial de `masterfilelist.txt` suele venir cortada)."""
    out: list[ListedFile] = []
    for line in text.splitlines():
        m = _LISTING_LINE.match(line.strip())
        if m is None:
            continue
        name = _NAME.match(m.group(3))
        if name is None:
            continue
        try:
            batch_at = parse_stamp(name.group(1))
        except ValueError:
            continue
        if not is_batch_time(batch_at):
            continue
        kind = "export" if name.group(2) == "export.CSV" else "gkg"
        out.append(ListedFile(batch_at, kind, int(m.group(1)), m.group(2)))
    return out


def unzip_single(data: bytes, max_bytes: int) -> bytes:
    """El único CSV del zip, en memoria: el zip nunca se escribe a disco (ADR 0020 §4.8)."""
    try:
        with zipfile.ZipFile(io.BytesIO(data)) as zf:
            infos = zf.infolist()
            if len(infos) != 1:
                raise UnreadableFileError(f"el zip trae {len(infos)} archivos, se esperaba 1")
            if infos[0].file_size > max_bytes:
                raise UnreadableFileError(f"descomprimido pesa {infos[0].file_size} B")
            with zf.open(infos[0]) as f:
                body = f.read(max_bytes + 1)
    except zipfile.BadZipFile as e:
        raise UnreadableFileError(f"no es un zip: {e}") from e
    if len(body) > max_bytes:
        raise UnreadableFileError("descomprimido pasa el tope")
    return body


def _rows(raw: bytes) -> Iterator[list[str]]:
    # Se corta por \n en bytes: un título puede traer separadores de línea de Unicode.
    for line in raw.split(b"\n"):
        line = line.rstrip(b"\r")
        if line:
            yield line.decode("utf-8", errors="replace").split("\t")


def _dec(text: str) -> Decimal:
    d = Decimal(text)
    if not d.is_finite():
        raise InvalidOperation(text)
    return d


def dec_str(d: Decimal) -> str:
    """Decimal como string sin exponente (los contratos no aceptan `1E-5`)."""
    s = format(d, "f")
    return "0" if s in ("-0", "") else s


def _code(text: str, pattern: re.Pattern[str]) -> str | None:
    return text if pattern.match(text) else None


@dataclass(frozen=True)
class GdeltEvent:
    """Un documento de `gdelt_event.v1`."""

    global_event_id: int
    batch_at: datetime
    available_at: datetime
    retrieved_at: datetime
    event_date: date
    event_code: str
    event_base_code: str
    event_root_code: str
    quad_class: int
    goldstein_scale: Decimal
    num_mentions: int
    num_sources: int
    num_articles: int
    avg_tone: Decimal
    actor1_country_code: str | None
    actor1_type1_code: str | None
    actor2_country_code: str | None
    actor2_type1_code: str | None
    action_country_code: str | None
    source_url: str

    def to_contract(self) -> dict[str, object]:
        return {
            "global_event_id": self.global_event_id,
            "batch_at": utc(self.batch_at),
            "available_at": utc(self.available_at),
            "retrieved_at": utc(self.retrieved_at),
            "event_date": self.event_date.isoformat(),
            "event_code": self.event_code,
            "event_base_code": self.event_base_code,
            "event_root_code": self.event_root_code,
            "quad_class": self.quad_class,
            "goldstein_scale": dec_str(self.goldstein_scale),
            "num_mentions": self.num_mentions,
            "num_sources": self.num_sources,
            "num_articles": self.num_articles,
            "avg_tone": dec_str(self.avg_tone),
            "actor1_country_code": self.actor1_country_code,
            "actor1_type1_code": self.actor1_type1_code,
            "actor2_country_code": self.actor2_country_code,
            "actor2_type1_code": self.actor2_type1_code,
            "action_country_code": self.action_country_code,
            "source_url": self.source_url,
        }


@dataclass(frozen=True)
class GdeltArticle:
    """Un documento de `gdelt_article.v1`."""

    gkg_record_id: str
    batch_at: datetime
    available_at: datetime
    retrieved_at: datetime
    source_domain: str
    url: str
    title: str | None
    translated: bool
    themes: tuple[str, ...]
    countries: tuple[str, ...]
    tone: Decimal
    tone_positive: Decimal
    tone_negative: Decimal
    tone_polarity: Decimal
    word_count: int

    def to_contract(self) -> dict[str, object]:
        return {
            "gkg_record_id": self.gkg_record_id,
            "batch_at": utc(self.batch_at),
            "available_at": utc(self.available_at),
            "retrieved_at": utc(self.retrieved_at),
            "source_domain": self.source_domain,
            "url": self.url,
            "title": self.title,
            "translated": self.translated,
            "themes": list(self.themes),
            "countries": list(self.countries),
            "tone": dec_str(self.tone),
            "tone_positive": dec_str(self.tone_positive),
            "tone_negative": dec_str(self.tone_negative),
            "tone_polarity": dec_str(self.tone_polarity),
            "word_count": self.word_count,
        }


def utc(ts: datetime) -> str:
    return ts.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


@dataclass(frozen=True)
class Times:
    """Las tres horas de una fila (ADR 0020 §3)."""

    batch_at: datetime
    available_at: datetime
    retrieved_at: datetime


def parse_events(raw: bytes, times: Times, cfg: GdeltConfig) -> tuple[int, list[GdeltEvent]]:
    """(filas leídas, eventos que pasan el filtro). Falla el lote entero si un `DATEADDED` no es
    la hora del lote. Una fila rota (columnas o números) se descarta sola."""
    read = 0
    out: list[GdeltEvent] = []
    stamp = f"{times.batch_at:%Y%m%d%H%M%S}"
    for f in _rows(raw):
        read += 1
        if len(f) != EV_COLS:
            continue
        if f[EV_DATEADDED] != stamp:
            raise BatchMismatchError(
                f"DATEADDED {f[EV_DATEADDED]!r} distinto de la hora del lote {stamp}"
            )
        if f[EV_IS_ROOT] != "1" or f[EV_ROOT] not in cfg.root_codes:
            continue
        try:
            num_articles = int(f[EV_ARTICLES])
            if num_articles < cfg.min_num_articles:
                continue
            ev = GdeltEvent(
                global_event_id=int(f[EV_ID]),
                batch_at=times.batch_at,
                available_at=times.available_at,
                retrieved_at=times.retrieved_at,
                event_date=datetime.strptime(f[EV_SQLDATE], "%Y%m%d").date(),
                event_code=f[EV_CODE],
                event_base_code=f[EV_BASE],
                event_root_code=f[EV_ROOT],
                quad_class=int(f[EV_QUAD]),
                goldstein_scale=_dec(f[EV_GOLDSTEIN]),
                num_mentions=int(f[EV_MENTIONS]),
                num_sources=int(f[EV_SOURCES]),
                num_articles=num_articles,
                avg_tone=_dec(f[EV_TONE]),
                actor1_country_code=_code(f[EV_A1_COUNTRY], _ACTOR_CODE),
                actor1_type1_code=_code(f[EV_A1_TYPE1], _ACTOR_CODE),
                actor2_country_code=_code(f[EV_A2_COUNTRY], _ACTOR_CODE),
                actor2_type1_code=_code(f[EV_A2_TYPE1], _ACTOR_CODE),
                action_country_code=_code(f[EV_ACTION_COUNTRY], _FIPS),
                source_url=f[EV_URL].strip(),
            )
        except (ValueError, InvalidOperation):
            continue
        if (
            ev.global_event_id <= 0
            or not 1 <= ev.quad_class <= 4
            or not all(_CAMEO.match(c) for c in (ev.event_code, ev.event_base_code))
            or min(ev.num_mentions, ev.num_sources) < 0
            or not ev.source_url
        ):
            continue
        out.append(ev)
    return read, out


def _title(extras: str) -> str | None:
    m = _TITLE.search(extras)
    if m is None:
        return None
    # Tal como lo da GDELT, sin traducir; solo se deshacen las entidades HTML (`&amp;`).
    title = " ".join(html.unescape(m.group(1)).split())
    return title or None


def _countries(locations: str) -> tuple[str, ...]:
    # Cada lugar: Tipo#Nombre#País#ADM1#ADM2#Lat#Long#FeatureID#Offset. Solo el país (FIPS).
    codes = set()
    for loc in locations.split(";"):
        parts = loc.split("#")
        if len(parts) > 2 and _FIPS.match(parts[2]):
            codes.add(parts[2])
    return tuple(sorted(codes))


def parse_articles(raw: bytes, times: Times, cfg: GdeltConfig) -> tuple[int, list[GdeltArticle]]:
    """(filas leídas, notas con algún tema de la lista). Falla el lote entero si `V2.1DATE` o el
    prefijo de `GKGRECORDID` no son la hora del lote."""
    read = 0
    out: list[GdeltArticle] = []
    stamp = f"{times.batch_at:%Y%m%d%H%M%S}"
    for f in _rows(raw):
        read += 1
        if len(f) != GKG_COLS:
            continue
        rid = _RECORD_ID.match(f[GKG_ID])
        if f[GKG_DATE] != stamp or rid is None or rid.group(1) != stamp:
            raise BatchMismatchError(
                f"GKG {f[GKG_ID]!r} / V2.1DATE {f[GKG_DATE]!r} distintos del lote {stamp}"
            )
        themes = tuple(sorted(cfg.themes.intersection(f[GKG_THEMES].split(";"))))
        if not themes:
            continue
        tone = f[GKG_TONE].split(",")
        domain, url = f[GKG_DOMAIN].strip(), f[GKG_URL].strip()
        if len(tone) < 7 or not domain or not url:
            continue
        try:
            article = GdeltArticle(
                gkg_record_id=f[GKG_ID],
                batch_at=times.batch_at,
                available_at=times.available_at,
                retrieved_at=times.retrieved_at,
                source_domain=domain,
                url=url,
                title=_title(f[GKG_EXTRAS]),
                translated=rid.group(2) == "T",
                themes=themes,
                countries=_countries(f[GKG_LOCATIONS]),
                tone=_dec(tone[0]),
                tone_positive=_dec(tone[1]),
                tone_negative=_dec(tone[2]),
                tone_polarity=_dec(tone[3]),
                word_count=int(tone[6]),
            )
        except (ValueError, InvalidOperation):
            continue
        if article.word_count < 0:
            continue
        out.append(article)
    return read, out
