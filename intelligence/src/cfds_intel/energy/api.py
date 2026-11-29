"""Cliente de la API v2 de la EIA (ADR 0021 §1, §2 y §4).

La clave viaja en la URL (`api_key=`). Por eso:
- la URL completa nunca se imprime ni se guarda; `source_url` va sin la clave;
- todo error se vuelve `EiaApiError` con el texto pasado por `redact` (`[REDACTED]`) y sin la
  excepción original encadenada (su texto o su traceback podrían llevar la URL);
- sin `EIA_API_KEY`, falla con un error claro (no hay plan B silencioso).

Un pedido por serie, uno por vez, con al menos `min_interval_secs` entre pedidos. Ante 403 o 429
(clave suspendida o límite), `EiaRateLimitError`: el comando se frena y no reintenta.
"""

import json
import re
import time as time_mod
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from datetime import date
from decimal import Decimal, InvalidOperation
from typing import Any

from cfds_intel.energy.config import EiaConfig, Series
from cfds_intel.net import https_get

ENV_KEY = "EIA_API_KEY"
_KEY_IN_URL = re.compile(r"(api_key=)[^&\s'\"<>]*", re.IGNORECASE)


class EiaApiError(RuntimeError):
    """La API no dio lo esperado. El mensaje ya viene sin la clave."""


class EiaRateLimitError(EiaApiError):
    """403 o 429: clave suspendida o límite. Se frena todo, sin reintentar (ADR 0021 §4.4)."""


class MissingKeyError(EiaApiError):
    """No hay `EIA_API_KEY` en el entorno."""


def redact(text: str, key: str | None = None) -> str:
    """Borra la clave de un texto: el parámetro `api_key=` y la clave literal donde aparezca."""
    out = _KEY_IN_URL.sub(r"\1[REDACTED]", text)
    if key:
        out = out.replace(key, "[REDACTED]")
        quoted = urllib.parse.quote(key, safe="")
        if quoted != key:
            out = out.replace(quoted, "[REDACTED]")
    return out


def require_key(env: dict[str, str]) -> str:
    key = env.get(ENV_KEY, "").strip()
    if not key:
        raise MissingKeyError(
            f"falta {ENV_KEY} en el entorno: la crea el dueño en "
            "https://www.eia.gov/opendata/register.php y la pone en el .env del Mac mini "
            "(ADR 0021 §2). Sin clave no se lee nada."
        )
    return key


def source_url(cfg: EiaConfig, series: Series) -> str:
    """La URL de la serie **sin** la clave: es la que se guarda."""
    return cfg.base_url + urllib.parse.quote(series.id, safe="._")


Opener = Callable[[urllib.request.Request, int], bytes]


@dataclass(frozen=True)
class Point:
    period_end: date
    value: Decimal


@dataclass
class Client:
    cfg: EiaConfig
    key: str
    opener: Opener = https_get
    sleep: Callable[[float], None] = time_mod.sleep
    clock: Callable[[], float] = time_mod.monotonic
    _last: float | None = None

    def fetch(self, series: Series) -> list[Point]:
        """Todos los valores semanales de una serie, en orden. Un solo pedido."""
        if self._last is not None:
            wait = self.cfg.min_interval_secs - (self.clock() - self._last)
            if wait > 0:
                self.sleep(wait)
        url = source_url(self.cfg, series) + "?" + urllib.parse.urlencode({"api_key": self.key})
        req = urllib.request.Request(  # noqa: S310 (https, validado en load_config)
            url, headers={"User-Agent": self.cfg.user_agent, "Accept": "application/json"}
        )
        try:
            body = self.opener(req, self.cfg.timeout_secs)
        except urllib.error.HTTPError as e:
            msg = redact(f"{series.id}: la API respondió {e.code} ({e.reason})", self.key)
            if e.code in (403, 429):
                raise EiaRateLimitError(msg + ". Se frena sin reintentar.") from None
            raise EiaApiError(msg) from None
        except Exception as e:  # cualquier error de red sale sin la clave
            raise EiaApiError(redact(f"{series.id}: {type(e).__name__}: {e}", self.key)) from None
        finally:
            self._last = self.clock()
        try:
            return parse_response(series, body)
        except EiaApiError as e:
            raise EiaApiError(redact(str(e), self.key)) from None


def parse_response(series: Series, body: bytes) -> list[Point]:
    """JSON de `/v2/seriesid/<id>` → puntos. Los números se leen como `Decimal` (nunca float).

    Cualquier cosa rara (error de la API, período que no es un viernes, valor no numérico,
    semana repetida, más filas que las devueltas) rechaza toda la serie."""
    try:
        doc: Any = json.loads(body, parse_float=Decimal, parse_int=Decimal)
    except (ValueError, UnicodeDecodeError) as e:
        raise EiaApiError(f"{series.id}: la respuesta no es JSON") from e
    if not isinstance(doc, dict):
        raise EiaApiError(f"{series.id}: respuesta inesperada")
    if "error" in doc:
        raise EiaApiError(f"{series.id}: la API dio un error: {str(doc['error'])[:200]}")
    resp = doc.get("response")
    data = resp.get("data") if isinstance(resp, dict) else None
    if not isinstance(data, list):
        raise EiaApiError(f"{series.id}: la respuesta no trae response.data")
    total = resp.get("total") if isinstance(resp, dict) else None
    if total is not None and int(str(total)) > len(data):
        raise EiaApiError(
            f"{series.id}: la API tiene {total} filas y devolvió {len(data)} (falta paginar)"
        )
    out: dict[date, Decimal] = {}
    for row in data:
        if not isinstance(row, dict):
            raise EiaApiError(f"{series.id}: fila inesperada {row!r}")
        try:
            day = date.fromisoformat(str(row.get("period")))
        except ValueError as e:
            raise EiaApiError(f"{series.id}: período inválido {row.get('period')!r}") from e
        if day.weekday() != 4:
            raise EiaApiError(f"{series.id}: el período {day} no es viernes")
        raw = row.get("value")
        if raw is None:
            continue  # semana sin dato: queda vacía, nunca interpolada
        try:
            value = Decimal(str(raw).strip())
        except InvalidOperation as e:
            raise EiaApiError(f"{series.id} {day}: {raw!r} no es un número") from e
        if not value.is_finite():
            raise EiaApiError(f"{series.id} {day}: {raw!r} no es un número")
        if day in out:
            raise EiaApiError(f"{series.id}: semana repetida {day}")
        out[day] = value
    return [Point(d, out[d]) for d in sorted(out)]
