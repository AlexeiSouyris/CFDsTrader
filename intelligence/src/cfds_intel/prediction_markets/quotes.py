"""Fotos de mercados binarios de Kalshi y Polymarket (ADR 0028, #1129).

Formas leídas el 01-12-2026 (documentación oficial y una respuesta real de cada una):

- Kalshi `GET /events?series_ticker=S&status=open` → `{"events": [{event_ticker, title}]}`;
  `GET /markets?series_ticker=S&status=open&limit=N[&cursor=C]` → `{"markets": [...], "cursor"}`,
  con `ticker`, `event_ticker`, `title`, `yes_sub_title`, `strike_type`, `floor_strike`,
  `cap_strike`, `close_time`, `yes_bid_dollars`, `yes_ask_dollars`, `last_price_dollars` (texto
  en dólares), `volume_fp`, `open_interest_fp`, `updated_time`.
- Polymarket `GET /tags/slug/{slug}` → `{"id": "100196", ...}`;
  `GET /events/keyset?closed=false&limit=N&tag_id=T[&after_cursor=C]` → `{"events": [...],
  "next_cursor"}`; cada evento con `slug`, `title` y `markets`, cada mercado con `id`, `question`,
  `groupItemTitle`, `outcomes` y `outcomePrices` (texto con JSON), `bestBid`, `bestAsk`,
  `lastTradePrice`, `volumeNum`, `endDate`, `closed`, `active`, `updatedAt`.

Polymarket documenta `outcomes`, `outcomePrices` y `clobTokenIds` como texto con JSON y que pueden
ser `null` (docs.polymarket.com, referencia de `GET /markets`, leída el 02-12-2026); se aceptan
también como lista. Un mercado con `active: false` (por ejemplo, `outcomePrices: null`) no cotiza
y se salta (#1129: la corrida del 02-12-2026 se cortaba por eso).

Solo mercados binarios abiertos (`outcomes` = Yes/No en Polymarket). Un mercado mal formado (precio
fuera de [0, 1], campo obligatorio con otro tipo) se salta, se anota y se cuenta; si en una
plataforma se saltan más de `common.max_bad_markets`, falla la plataforma entera y no se guarda
nada de ella. Si la respuesta misma está mal (sin `events`/`markets`), también falla entera. Los
números se leen como `Decimal` (nunca `float`). §5b: la foto vale desde `retrieved_at`, la hora en
que terminó la lectura de esa plataforma.
"""

import json
import time
import urllib.parse
import urllib.request
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from decimal import Decimal, InvalidOperation
from typing import Any

import psycopg

from cfds_intel.prediction_markets.config import (
    Common,
    PredictionMarketsConfig,
    PredictionMarketsError,
    Venue,
)
from cfds_intel.utc import utc_z

Opener = Callable[[urllib.request.Request, int], bytes]
# Cuántos mercados salteados se anotan uno por uno en el log (el resto, solo la cuenta).
SHOWN_BAD = 5
Json = dict[str, Any]


@dataclass(frozen=True)
class Quote:
    """Una fila de `prediction_market_quotes` (contrato `prediction_market_quote.v1`)."""

    venue: str
    market_id: str
    event_id: str
    event_title: str
    question: str
    label: str | None
    tag: str
    strike_type: str | None
    floor_strike: Decimal | None
    cap_strike: Decimal | None
    close_time: datetime | None
    yes_bid: Decimal | None
    yes_ask: Decimal | None
    last_price: Decimal | None
    volume: Decimal | None
    open_interest: Decimal | None
    source_updated_at: datetime | None
    retrieved_at: datetime

    def to_contract(self) -> dict[str, str | None]:
        def d(v: Decimal | None) -> str | None:
            return None if v is None else str(v)

        def t(v: datetime | None) -> str | None:
            return None if v is None else utc_z(v)

        return {
            "venue": self.venue,
            "market_id": self.market_id,
            "event_id": self.event_id,
            "event_title": self.event_title,
            "question": self.question,
            "label": self.label,
            "tag": self.tag,
            "strike_type": self.strike_type,
            "floor_strike": d(self.floor_strike),
            "cap_strike": d(self.cap_strike),
            "close_time": t(self.close_time),
            "yes_bid": d(self.yes_bid),
            "yes_ask": d(self.yes_ask),
            "last_price": d(self.last_price),
            "volume": d(self.volume),
            "open_interest": d(self.open_interest),
            "source_updated_at": t(self.source_updated_at),
            "retrieved_at": utc_z(self.retrieved_at),
        }


def _doc(body: bytes) -> Json:
    try:
        doc = json.loads(body, parse_float=Decimal)
    except ValueError as e:
        raise PredictionMarketsError(f"la respuesta no es JSON: {e}") from e
    if not isinstance(doc, dict):
        raise PredictionMarketsError("la respuesta no es un objeto")
    return doc


def _text(v: object, what: str, *, max_len: int, required: bool = True) -> str | None:
    if v is None or v == "":
        if required:
            raise PredictionMarketsError(f"falta {what}")
        return None
    if not isinstance(v, str):
        raise PredictionMarketsError(f"{what} no es texto: {v!r}")
    return v[:max_len]


def _req(v: object, what: str, max_len: int) -> str:
    s = _text(v, what, max_len=max_len)
    if s is None:  # pragma: no cover (_text con required=True nunca devuelve None)
        raise PredictionMarketsError(f"falta {what}")
    return s


def _dec(v: object, what: str) -> Decimal | None:
    if v is None or v == "":
        return None
    if isinstance(v, bool) or not isinstance(v, str | int | Decimal):
        raise PredictionMarketsError(f"{what} no es un número: {v!r}")
    try:
        d = Decimal(v)
    except InvalidOperation as e:
        raise PredictionMarketsError(f"{what} no es un número: {v!r}") from e
    if not d.is_finite():
        raise PredictionMarketsError(f"{what} no es finito")
    return d


def _price(v: object, what: str) -> Decimal | None:
    d = _dec(v, what)
    if d is not None and not Decimal(0) <= d <= Decimal(1):
        raise PredictionMarketsError(f"{what} fuera de [0, 1]: {d}")
    return d


def _nonneg(v: object, what: str) -> Decimal | None:
    d = _dec(v, what)
    if d is not None and d < 0:
        raise PredictionMarketsError(f"{what} negativo: {d}")
    return d


def _time(v: object, what: str) -> datetime | None:
    if v is None or v == "":
        return None
    if not isinstance(v, str):
        raise PredictionMarketsError(f"{what} no es una fecha: {v!r}")
    try:
        t = datetime.fromisoformat(v.replace("Z", "+00:00"))
    except ValueError as e:
        raise PredictionMarketsError(f"{what} no es una fecha: {v!r}") from e
    if t.tzinfo is None:
        raise PredictionMarketsError(f"{what} sin zona horaria: {v!r}")
    return t.astimezone(UTC)


def _list(doc: Json, key: str) -> list[Json]:
    items = doc.get(key)
    if not isinstance(items, list) or not all(isinstance(i, dict) for i in items):
        raise PredictionMarketsError(f"la respuesta no trae '{key}' como lista de objetos")
    return items


def _cursor(doc: Json, key: str) -> str | None:
    c = doc.get(key)
    if c is None or c == "":
        return None
    if not isinstance(c, str):
        raise PredictionMarketsError(f"{key} no es texto")
    return c


def kalshi_events(doc: Json) -> dict[str, str]:
    """event_ticker → título."""
    out = {}
    for e in _list(doc, "events"):
        out[_req(e.get("event_ticker"), "event_ticker", 300)] = (
            _text(e.get("title"), "title", max_len=500, required=False) or ""
        )
    return out


def _keep(bad: list[str] | None, e: PredictionMarketsError) -> None:
    """Sin `bad`, el error sube; con `bad`, se anota y el mercado se salta."""
    if bad is None:
        raise e
    bad.append(str(e))


def kalshi_quotes(
    doc: Json,
    series: str,
    titles: dict[str, str],
    at: datetime,
    bad: list[str] | None = None,
) -> list[Quote]:
    out = []
    for m in _list(doc, "markets"):
        try:
            out.append(_kalshi_quote(m, series, titles, at))
        except PredictionMarketsError as e:
            _keep(bad, e)
    return out


def _kalshi_quote(m: Json, series: str, titles: dict[str, str], at: datetime) -> Quote:
    ticker = _req(m.get("ticker"), "ticker", 200)
    event = _req(m.get("event_ticker"), f"{ticker} event_ticker", 300)
    label = _text(m.get("yes_sub_title"), f"{ticker} yes_sub_title", max_len=300, required=False)
    question = _text(m.get("title"), f"{ticker} title", max_len=1000, required=False)
    return Quote(
        "kalshi",
        ticker,
        event,
        titles.get(event, ""),
        question or label or ticker,
        label,
        series,
        _text(m.get("strike_type"), f"{ticker} strike_type", max_len=40, required=False),
        _dec(m.get("floor_strike"), f"{ticker} floor_strike"),
        _dec(m.get("cap_strike"), f"{ticker} cap_strike"),
        _time(m.get("close_time"), f"{ticker} close_time"),
        _price(m.get("yes_bid_dollars"), f"{ticker} yes_bid_dollars"),
        _price(m.get("yes_ask_dollars"), f"{ticker} yes_ask_dollars"),
        _price(m.get("last_price_dollars"), f"{ticker} last_price_dollars"),
        _nonneg(m.get("volume_fp"), f"{ticker} volume_fp"),
        _nonneg(m.get("open_interest_fp"), f"{ticker} open_interest_fp"),
        _time(m.get("updated_time"), f"{ticker} updated_time"),
        at,
    )


def _json_list(v: object, what: str) -> list[object]:
    """Lista, o texto con una lista en JSON (la forma documentada de la Gamma API)."""
    if isinstance(v, str):
        try:
            v = json.loads(v, parse_float=Decimal)
        except ValueError as e:
            raise PredictionMarketsError(f"{what} no es JSON: {v!r}") from e
    if not isinstance(v, list):
        raise PredictionMarketsError(f"{what} no es una lista: {v!r}")
    return v


def polymarket_quotes(
    doc: Json, tag: str, at: datetime, bad: list[str] | None = None
) -> list[Quote]:
    """Mercados binarios abiertos de los eventos de una página.

    Sin `bad`, el primer mercado mal formado hace fallar todo; con `bad`, se anota y se salta.
    """
    out = []
    for e in _list(doc, "events"):
        slug = _req(e.get("slug"), "slug del evento", 300)
        title = _text(e.get("title"), f"{slug} title", max_len=500, required=False) or ""
        for m in _list(e, "markets"):
            try:
                q = _polymarket_quote(m, slug, title, tag, at)
            except PredictionMarketsError as err:
                _keep(bad, err)
                continue
            if q is not None:
                out.append(q)
    return out


def _polymarket_quote(m: Json, slug: str, title: str, tag: str, at: datetime) -> Quote | None:
    """None: cerrado, inactivo o no binario Sí/No (no es un error)."""
    mid = _req(str(m.get("id")) if m.get("id") is not None else None, "id del mercado", 200)
    if m.get("closed") is True or m.get("active") is False:
        return None
    outcomes = _json_list(m.get("outcomes"), f"{mid} outcomes")
    if outcomes != ["Yes", "No"]:
        return None
    prices = _json_list(m.get("outcomePrices"), f"{mid} outcomePrices")
    if len(prices) != 2:
        raise PredictionMarketsError(f"{mid}: outcomePrices no tiene dos precios")
    last = _price(m.get("lastTradePrice"), f"{mid} lastTradePrice")
    # Sin último precio, el precio del Sí publicado (outcomePrices[0]).
    if last is None:
        last = _price(prices[0], f"{mid} outcomePrices[0]")
    return Quote(
        "polymarket",
        mid,
        slug,
        title,
        _req(m.get("question"), f"{mid} question", 1000),
        _text(m.get("groupItemTitle"), f"{mid} groupItemTitle", max_len=300, required=False),
        tag,
        None,
        None,
        None,
        _time(m.get("endDate"), f"{mid} endDate"),
        _price(m.get("bestBid"), f"{mid} bestBid"),
        _price(m.get("bestAsk"), f"{mid} bestAsk"),
        last,
        _nonneg(m.get("volumeNum"), f"{mid} volumeNum"),
        None,
        _time(m.get("updatedAt"), f"{mid} updatedAt"),
        at,
    )


class Client:
    """Pedidos GET con pausa entre uno y otro."""

    def __init__(self, common: Common, opener: Opener, sleep: Callable[[float], None]) -> None:
        self.common, self.opener, self.sleep = common, opener, sleep
        self.count = 0

    def get(self, base: str, path: str, params: dict[str, str | int]) -> Json:
        if self.count:
            self.sleep(self.common.min_interval_secs)
        self.count += 1
        url = f"{base}{path}" + (f"?{urllib.parse.urlencode(params)}" if params else "")
        req = urllib.request.Request(  # noqa: S310 (https, validado en load_config)
            url, headers={"User-Agent": self.common.user_agent, "Accept": "application/json"}
        )
        return _doc(self.opener(req, self.common.timeout_secs))


def _check_bad(name: str, bad: list[str], cap: int) -> None:
    if len(bad) > cap:
        raise PredictionMarketsError(
            f"{name}: {len(bad)} mercados mal formados (tope {cap}); primero: {bad[0]}"
        )


def fetch_kalshi(
    v: Venue, client: Client, now: Callable[[], datetime], bad: list[str]
) -> list[Quote]:
    raw: list[tuple[str, Json, dict[str, str]]] = []
    for series in v.tags:
        base = {"series_ticker": series, "status": "open"}
        titles = kalshi_events(client.get(v.base_url, "/events", {**base, "limit": 200}))
        cursor: str | None = None
        for _ in range(v.max_pages):
            params: dict[str, str | int] = {**base, "limit": v.page_limit}
            if cursor:
                params["cursor"] = cursor
            doc = client.get(v.base_url, "/markets", params)
            raw.append((series, doc, titles))
            cursor = _cursor(doc, "cursor")
            if cursor is None or not doc.get("markets"):
                break
    at = now()
    out = [q for s, doc, titles in raw for q in kalshi_quotes(doc, s, titles, at, bad)]
    _check_bad("kalshi", bad, client.common.max_bad_markets)
    return out


def fetch_polymarket(
    v: Venue, client: Client, now: Callable[[], datetime], bad: list[str]
) -> list[Quote]:
    raw: list[tuple[str, Json]] = []
    for slug in v.tags:
        tag = client.get(v.base_url, f"/tags/slug/{urllib.parse.quote(slug)}", {})
        tag_id = tag.get("id")
        if not isinstance(tag_id, str | int) or isinstance(tag_id, bool):
            raise PredictionMarketsError(f"etiqueta {slug}: sin id")
        cursor: str | None = None
        for _ in range(v.max_pages):
            params: dict[str, str | int] = {
                "closed": "false",
                "limit": v.page_limit,
                "tag_id": tag_id,
            }
            if cursor:
                params["after_cursor"] = cursor
            doc = client.get(v.base_url, "/events/keyset", params)
            raw.append((slug, doc))
            cursor = _cursor(doc, "next_cursor")
            if cursor is None or not doc.get("events"):
                break
    at = now()
    seen: set[str] = set()
    out = []
    # El mismo mercado puede venir en dos etiquetas: una sola fila (la primera etiqueta de config).
    for slug, doc in raw:
        for q in polymarket_quotes(doc, slug, at, bad):
            if q.market_id not in seen:
                seen.add(q.market_id)
                out.append(q)
    _check_bad("polymarket", bad, client.common.max_bad_markets)
    return out


def insert_quotes(conn: psycopg.Connection, quotes: Sequence[Quote]) -> int:
    """Todo o nada: una transacción por plataforma."""
    if not quotes:
        return 0
    n = 0
    with conn.transaction(), conn.cursor() as cur:
        for q in quotes:
            cur.execute(
                """
                INSERT INTO prediction_market_quotes
                    (venue, market_id, event_id, event_title, question, label, tag, strike_type,
                     floor_strike, cap_strike, close_time, yes_bid, yes_ask, last_price, volume,
                     open_interest, source_updated_at, retrieved_at)
                VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                ON CONFLICT ON CONSTRAINT prediction_market_quotes_key DO NOTHING
                """,
                (
                    q.venue,
                    q.market_id,
                    q.event_id,
                    q.event_title,
                    q.question,
                    q.label,
                    q.tag,
                    q.strike_type,
                    q.floor_strike,
                    q.cap_strike,
                    q.close_time,
                    q.yes_bid,
                    q.yes_ask,
                    q.last_price,
                    q.volume,
                    q.open_interest,
                    q.source_updated_at,
                    q.retrieved_at,
                ),
            )
            n += cur.rowcount
    return n


def purge(conn: psycopg.Connection, retention_days: int, now: datetime) -> int:
    if retention_days < 31:
        raise ValueError("la retención es de al menos 31 días")
    with conn.transaction(), conn.cursor() as cur:
        cur.execute("SET LOCAL cfds.pm_retention = 'on'")
        cur.execute(
            "DELETE FROM prediction_market_quotes WHERE retrieved_at < %s",
            (now - timedelta(days=retention_days),),
        )
        return cur.rowcount


@dataclass
class Report:
    requests: int = 0
    saved: dict[str, int] = field(default_factory=dict)
    failed: list[str] = field(default_factory=list)
    skipped: dict[str, int] = field(default_factory=dict)
    purged: int = 0


def run(
    cfg: PredictionMarketsConfig,
    opener: Opener,
    conn: psycopg.Connection,
    now: Callable[[], datetime],
    log: Callable[[str], None],
    sleep: Callable[[float], None] = time.sleep,
) -> Report:
    """Cada plataforma encendida por separado: si una falla, se anota y la otra se guarda igual."""
    client = Client(cfg.common, opener, sleep)
    rep = Report()
    venues = (
        ("kalshi", cfg.kalshi, fetch_kalshi),
        ("polymarket", cfg.polymarket, fetch_polymarket),
    )
    for name, v, fetch in venues:
        if not v.enabled:
            continue
        bad: list[str] = []
        try:
            rep.saved[name] = insert_quotes(conn, fetch(v, client, now, bad))
        except (PredictionMarketsError, OSError) as e:
            rep.failed.append(name)
            log(f"⚠️  mercados de predicción {name}: {type(e).__name__}: {e}")
        if bad:
            rep.skipped[name] = len(bad)
            for msg in bad[:SHOWN_BAD]:
                log(f"mercados de predicción {name}: mercado salteado: {msg}")
            if len(bad) > SHOWN_BAD:
                log(f"mercados de predicción {name}: … y {len(bad) - SHOWN_BAD} más salteados")
    rep.requests = client.count
    rep.purged = purge(conn, cfg.common.retention_days, now())
    return rep
