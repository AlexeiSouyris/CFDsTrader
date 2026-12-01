"""Herramientas del copiloto (#1124): rutas GET del gateway local, de una lista cerrada.

- Solo `GET`, solo al `gateway_url` de la config (localhost), solo las rutas de `[[copilot.tool]]`
  y con parámetros que cumplen su expresión regular. Sin proxies y sin seguir redirecciones.
- Lleva la cookie de sesión de quien pregunta (la reenvía el gateway): el servicio no tiene
  credenciales propias ni lee `.env`.
- Lo que devuelve el gateway se recorta a `tool_max_chars` y se le pasa al modelo como **datos**.
"""

import json
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from typing import Any

from cfds_intel.copilot.config import CopilotConfig, Tool


class ToolError(ValueError):
    """Herramienta desconocida o parámetros fuera de la lista."""


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args: Any, **kwargs: Any) -> None:
        return None


def _default_get(url: str, headers: dict[str, str], timeout: int, limit: int) -> tuple[int, bytes]:
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), _NoRedirect())
    req = urllib.request.Request(url, headers=headers, method="GET")  # noqa: S310 (localhost)
    try:
        with opener.open(req, timeout=timeout) as resp:
            return int(resp.status), resp.read(limit)
    except urllib.error.HTTPError as e:
        return int(e.code), e.read(limit)


# (url, encabezados, espera, tope de bytes) → (estado, cuerpo)
Getter = Callable[[str, dict[str, str], int, int], tuple[int, bytes]]


class GatewayTools:
    def __init__(self, cfg: CopilotConfig, cookie: str | None, get: Getter = _default_get) -> None:
        self.cfg = cfg
        self.cookie = cookie
        self._get = get
        self.by_name = {t.name: t for t in cfg.tools}

    def specs(self) -> list[dict[str, Any]]:
        """Las herramientas en el formato de `tools` de `/api/chat` de Ollama."""
        return [
            {
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": {
                        "type": "object",
                        "properties": {p: {"type": "string"} for p in t.params},
                        "required": list(t.params),
                    },
                },
            }
            for t in self.cfg.tools
        ]

    def url(self, name: str, args: object) -> tuple[Tool, str]:
        """La URL de una llamada, o `ToolError` si no está permitida."""
        tool = self.by_name.get(name)
        if tool is None:
            raise ToolError(f"herramienta desconocida: {name!r}")
        if args is None or args == "":
            args = {}
        if not isinstance(args, dict):
            raise ToolError("los argumentos tienen que ser un objeto")
        extra = set(args) - set(tool.params)
        missing = set(tool.params) - set(args)
        if extra or missing:
            raise ToolError(
                f"{name}: parámetros de más {sorted(extra)} o de menos {sorted(missing)}"
            )
        for k, v in args.items():
            if not isinstance(v, str) or not tool.params[k].fullmatch(v):
                raise ToolError(f"{name}: valor no permitido para {k}")
        query = urllib.parse.urlencode(sorted(args.items()))
        return tool, f"{self.cfg.gateway_url}{tool.path}" + (f"?{query}" if query else "")

    def call(self, name: str, args: object) -> tuple[str, str]:
        """`(texto para el modelo, ruta)`. Los errores del gateway vuelven como texto."""
        tool, url = self.url(name, args)
        headers = {"Accept": "application/json"}
        if self.cookie:
            headers["Cookie"] = self.cookie
        limit = self.cfg.tool_max_chars * 4
        try:
            status, body = self._get(url, headers, self.cfg.tool_timeout_secs, limit)
        except OSError as e:
            return f"(el gateway no respondió: {type(e).__name__})", tool.path
        text = body.decode("utf-8", errors="replace")
        if status != 200:
            return f"(el gateway respondió {status}: {text[:200]})", tool.path
        try:
            text = json.dumps(json.loads(text), ensure_ascii=False, separators=(",", ":"))
        except ValueError:
            pass
        if len(text) > self.cfg.tool_max_chars:
            text = text[: self.cfg.tool_max_chars] + "…(recortado)"
        return text, tool.path
