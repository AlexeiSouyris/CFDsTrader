"""Descarga respetuosa de `data.gdeltproject.org` (ADR 0020 §4).

- Un pedido por vez y al menos `min_interval_secs` (≥ 1 s) entre pedidos.
- User-Agent de `config/gdelt.toml`, genérico y sin datos personales.
- Ante 403, 429 o una página HTML en lugar de datos (desafío anti-bots) se frena con
  `BlockedError`: no se reintenta ni se esquiva nada (ni proxies ni hacerse pasar por un navegador).
- Errores pasajeros (5xx, red): hasta `max_retries` reintentos, con espera creciente.
"""

import time
import urllib.error
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from datetime import datetime
from email.utils import parsedate_to_datetime

from cfds_intel.gdelt.config import BASE_URL_PREFIX, GdeltConfig
from cfds_intel.net import tls_context


class BlockedError(RuntimeError):
    """GDELT respondió 403, 429 o un desafío anti-bots: se frena todo hasta el próximo ciclo."""

    def __init__(self, url: str, status: int | None, detail: str) -> None:
        super().__init__(f"{url}: {detail}")
        self.url = url
        self.status = status
        self.detail = detail


class FetchFailedError(RuntimeError):
    """Falla de red o 5xx tras los reintentos."""

    def __init__(self, url: str, status: int | None, detail: str) -> None:
        super().__init__(f"{url}: {detail}")
        self.status = status
        self.detail = detail


@dataclass(frozen=True)
class Response:
    status: int
    body: bytes
    last_modified: datetime | None
    content_type: str


Opener = Callable[[urllib.request.Request, int], Response]


def urllib_opener(req: urllib.request.Request, timeout: int) -> Response:
    """Un pedido HTTPS con el almacén de certificados del sistema (`cfds_intel.net`)."""
    if not req.full_url.startswith(BASE_URL_PREFIX):
        raise ValueError(f"solo {BASE_URL_PREFIX}: {req.full_url!r}")
    try:
        with urllib.request.urlopen(req, timeout=timeout, context=tls_context()) as resp:  # noqa: S310 (solo https de GDELT, validado arriba)
            body: bytes = resp.read()
            return Response(
                resp.status,
                body,
                _http_date(resp.headers.get("Last-Modified")),
                resp.headers.get("Content-Type", ""),
            )
    except urllib.error.HTTPError as e:
        return Response(e.code, b"", None, e.headers.get("Content-Type", "") if e.headers else "")


def _http_date(value: str | None) -> datetime | None:
    if not value:
        return None
    try:
        return parsedate_to_datetime(value)
    except (TypeError, ValueError):
        return None


class Http:
    """Cliente de un solo hilo con pausa mínima entre pedidos."""

    def __init__(
        self,
        cfg: GdeltConfig,
        opener: Opener = urllib_opener,
        sleep: Callable[[float], None] = time.sleep,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self.cfg = cfg
        self._opener = opener
        self._sleep = sleep
        self._clock = clock
        self._last: float | None = None
        self.requests = 0

    def _wait_turn(self) -> None:
        if self._last is not None:
            wait = self.cfg.min_interval_secs - (self._clock() - self._last)
            if wait > 0:
                self._sleep(wait)
        self._last = self._clock()

    def get(self, name: str, byte_range: str | None = None) -> Response:
        """`name` relativo a `base_url`. 404 vuelve como respuesta (es un hueco, no un error)."""
        url = self.cfg.base_url + name
        headers = {"User-Agent": self.cfg.user_agent}
        if byte_range is not None:
            headers["Range"] = byte_range
        last_detail = ""
        last_status: int | None = None
        for attempt in range(self.cfg.max_retries + 1):
            if attempt:
                self._sleep(self.cfg.retry_backoff_secs * 2 ** (attempt - 1))
            self._wait_turn()
            self.requests += 1
            try:
                req = urllib.request.Request(url, headers=headers)  # noqa: S310 (base_url validada: solo https de GDELT)
                resp = self._opener(req, self.cfg.timeout_secs)
            except (urllib.error.URLError, TimeoutError, OSError) as e:
                last_status, last_detail = None, f"red: {e}"
                continue
            if resp.status in (403, 429):
                raise BlockedError(url, resp.status, f"HTTP {resp.status}")
            if resp.status in (200, 206) and resp.content_type.startswith("text/html"):
                raise BlockedError(url, resp.status, "respondió HTML (posible desafío anti-bots)")
            if resp.status >= 500:
                last_status, last_detail = resp.status, f"HTTP {resp.status}"
                continue
            return resp
        raise FetchFailedError(
            url, last_status, f"{last_detail} tras {self.cfg.max_retries} reintentos"
        )
