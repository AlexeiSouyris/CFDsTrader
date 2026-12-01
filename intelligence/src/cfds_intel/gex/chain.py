"""Cadena de opciones: lectura del JSON (campos de `[source.fields]`) y pedido a Cboe (ADR 0026).

Los campos no se pudieron verificar (403 de Cloudflare el 01-12-2026). Mientras el mapa esté
vacío, `parse_chain` falla sin devolver nada: no se inventan nombres de campos.

El vencimiento, el tipo y el strike salen del símbolo OSI (estándar de la OCC):
raíz + AAMMDD + C/P + strike * 1000 en 8 dígitos, por ejemplo `SPXW261204C06000000`.
"""

import json
import re
import urllib.error
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from datetime import date, datetime
from decimal import Decimal, InvalidOperation
from typing import Any

from cfds_intel.gex.config import Fields, GexError, SourceConfig
from cfds_intel.net import https_get
from cfds_intel.utc import utc_z

OSI = re.compile(r"^([A-Z]{1,6})\s*(\d{2})(\d{2})(\d{2})([CP])(\d{8})$")


@dataclass(frozen=True)
class Quote:
    """Un contrato de la cadena, tal como se guarda (`option_chain_quote.v1`)."""

    symbol: str
    root: str
    expiry: date
    option_type: str  # "C" o "P"
    strike: Decimal
    open_interest: Decimal
    iv: Decimal | None  # en fracción (0.15)
    gamma: Decimal | None  # la de la fuente, por 1 punto del subyacente

    def to_contract(
        self, source: str, underlying: str, retrieved_at: datetime, spot: Decimal
    ) -> dict[str, object]:
        return {
            "source": source,
            "underlying": underlying,
            "retrieved_at": utc_z(retrieved_at),
            "spot": str(spot),
            "symbol": self.symbol,
            "root": self.root,
            "expiry": self.expiry.isoformat(),
            "option_type": self.option_type,
            "strike": str(self.strike),
            "open_interest": str(self.open_interest),
            "iv": None if self.iv is None else str(self.iv),
            "gamma": None if self.gamma is None else str(self.gamma),
        }


@dataclass(frozen=True)
class Chain:
    spot: Decimal
    quotes: tuple[Quote, ...]


def parse_osi(symbol: str) -> tuple[str, date, str, Decimal]:
    m = OSI.match(symbol.strip())
    if m is None:
        raise GexError(f"símbolo que no es OSI: {symbol!r}")
    root, yy, mm, dd, cp, strike = m.groups()
    try:
        expiry = date(2000 + int(yy), int(mm), int(dd))
    except ValueError as e:
        raise GexError(f"{symbol!r}: fecha de vencimiento inválida") from e
    k = Decimal(strike) / 1000
    if k <= 0:
        raise GexError(f"{symbol!r}: strike no positivo")
    return root, expiry, cp, k


def _path(doc: Any, path: str) -> Any:
    cur = doc
    for part in path.split("."):
        if not isinstance(cur, dict) or part not in cur:
            raise GexError(f"falta el campo {path!r} en la respuesta")
        cur = cur[part]
    return cur


def _num(v: object, what: str, *, allow_none: bool = False) -> Decimal | None:
    if v is None or v == "":
        if allow_none:
            return None
        raise GexError(f"{what}: falta el valor")
    if isinstance(v, bool) or not isinstance(v, (int, float, str)):
        raise GexError(f"{what}: {v!r} no es un número")
    try:
        d = Decimal(str(v))
    except InvalidOperation as e:
        raise GexError(f"{what}: {v!r} no es un número") from e
    if not d.is_finite():
        raise GexError(f"{what}: {v!r} no es finito")
    return d


def _need(v: object, what: str) -> Decimal:
    d = _num(v, what)
    if d is None:
        raise GexError(f"{what}: falta el valor")
    return d


def parse_chain(text: str, fields: Fields) -> Chain:
    """JSON → cadena. Falla entero ante cualquier dato raro: nunca guarda a medias."""
    missing = fields.missing()
    if missing:
        raise GexError(
            f"campos sin verificar en [source.fields]: {missing} (ADR 0026): no se lee nada"
        )
    if text.lstrip().startswith("<"):
        raise GexError("la respuesta es HTML (¿desafío anti-bots?): se frena")
    try:
        doc = json.loads(text)
    except json.JSONDecodeError as e:
        raise GexError(f"la respuesta no es JSON: {e}") from e
    spot = _need(_path(doc, fields.spot_path), "spot")
    if spot <= 0:
        raise GexError("spot no positivo")
    items = _path(doc, fields.options_path)
    if not isinstance(items, list) or not items:
        raise GexError(f"{fields.options_path!r} no es una lista con contratos")
    scale = Decimal(100) if fields.iv_unit == "percent" else Decimal(1)
    quotes: list[Quote] = []
    seen: set[str] = set()
    for it in items:
        if not isinstance(it, dict):
            raise GexError("contrato que no es un objeto")
        sym = it.get(fields.symbol)
        if not isinstance(sym, str):
            raise GexError(f"contrato sin símbolo: {it!r}")
        root, expiry, cp, strike = parse_osi(sym)
        sym = sym.replace(" ", "")
        if sym in seen:
            raise GexError(f"contrato repetido: {sym}")
        seen.add(sym)
        oi = _need(it.get(fields.open_interest), f"{sym} open_interest")
        if oi < 0:
            raise GexError(f"{sym}: interés abierto negativo")
        iv = _num(it.get(fields.iv), f"{sym} iv", allow_none=True)
        if iv is not None:
            iv = iv / scale
            if iv < 0:
                raise GexError(f"{sym}: IV negativa")
            if iv == 0:
                iv = None  # la fuente pone 0 cuando no hay IV: no se inventa una
        gamma = (
            _num(it.get(fields.gamma), f"{sym} gamma", allow_none=True) if fields.gamma else None
        )
        if gamma is not None and gamma < 0:
            raise GexError(f"{sym}: gamma negativa")
        quotes.append(Quote(sym, root, expiry, cp, strike, oi, iv, gamma))
    return Chain(spot, tuple(quotes))


Opener = Callable[[urllib.request.Request, int], bytes]


def fetch_chain(cfg: SourceConfig, opener: Opener = https_get) -> str:
    """Una sola vez. Un 403 u otro error HTTP frena todo: no se reintenta ni se esquiva nada."""
    req = urllib.request.Request(  # noqa: S310 (https, validado en load_config)
        cfg.url, headers={"User-Agent": cfg.user_agent, "Accept": "application/json"}
    )
    try:
        return opener(req, cfg.timeout_secs).decode("utf-8")
    except urllib.error.HTTPError as e:
        raise GexError(f"Cboe respondió {e.code}: se frena sin reintentar (ADR 0026)") from e


def _kind(v: object) -> str:
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "bool"
    if isinstance(v, (int, float)):
        return "number"
    if isinstance(v, str):
        return "string"
    if isinstance(v, list):
        return "list"
    return "object"


def field_inventory(text: str, max_depth: int = 6, sample: int = 50) -> list[str]:
    """Claves y tipos del JSON, **sin valores**, para llenar `[source.fields]` (ADR 0026, opción B).

    Una línea por ruta con puntos (las de `options_path` y `spot_path`). En una lista se juntan las
    claves de sus primeros `sample` elementos bajo `ruta[]` (las de `symbol`, `open_interest`…).
    """
    if text.lstrip().startswith("<"):
        raise GexError("el archivo es HTML (¿página de desafío anti-bots?), no el JSON")
    try:
        doc = json.loads(text)
    except json.JSONDecodeError as e:
        raise GexError(f"el archivo no es JSON: {e}") from e
    found: dict[str, set[str]] = {}
    sizes: dict[str, int] = {}

    def walk(v: object, path: str, depth: int) -> None:
        key = path or "(raíz)"
        found.setdefault(key, set()).add(_kind(v))
        if depth >= max_depth:
            return
        if isinstance(v, dict):
            for k, child in v.items():
                walk(child, f"{path}.{k}" if path else str(k), depth + 1)
        elif isinstance(v, list):
            sizes[key] = max(sizes.get(key, 0), len(v))
            for child in v[:sample]:
                walk(child, f"{path}[]", depth + 1)

    walk(doc, "", 0)
    return [
        f"{p}: {'|'.join(sorted(found[p]))}" + (f" (largo {sizes[p]})" if p in sizes else "")
        for p in sorted(found)
    ]
