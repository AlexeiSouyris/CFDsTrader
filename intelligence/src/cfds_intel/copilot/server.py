"""Servicio HTTP local del copiloto (#1124). Lo llama solo el gateway (#1125).

- Escucha en `127.0.0.1` (`[copilot] bind`); nunca en otra interfaz.
- `POST /chat` con `copilot_request.v1` → `application/x-ndjson`, una línea `copilot_event.v1`
  por evento, a medida que salen (streaming). La conexión se cierra al terminar.
- `X-Cfds-Cookie`: la cookie de sesión de quien pregunta, que el gateway reenvía para que las
  herramientas lean con sus permisos. No se guarda ni se escribe en el log.
- Una respuesta por vez (un solo modelo): si ya hay otra en curso, 429.
- `GET /health` → `ok`.
"""

import json
import threading
from collections.abc import Callable
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from cfds_intel.copilot.chat import BadRequestError, answer, parse_request
from cfds_intel.copilot.config import CopilotConfig
from cfds_intel.copilot.tools import GatewayTools
from cfds_intel.llm.config import LlmConfig
from cfds_intel.llm.ollama import Ollama

ToolsFactory = Callable[[CopilotConfig, str | None], GatewayTools]


def make_server(
    llm: LlmConfig,
    cfg: CopilotConfig,
    client: Ollama,
    tools_for: ToolsFactory = GatewayTools,
    port: int | None = None,
) -> ThreadingHTTPServer:
    busy = threading.Semaphore(1)

    class Handler(BaseHTTPRequestHandler):
        server_version = "cfds-copilot"

        def log_message(self, format: str, *args: object) -> None:
            # Sin log de pedidos: ni preguntas ni cookies.
            return

        def _plain(self, status: int, text: str) -> None:
            body = text.encode()
            self.send_response(status)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self) -> None:
            if self.path == "/health":
                self._plain(200, "ok")
            else:
                self._plain(404, "no existe")

        def do_POST(self) -> None:
            if self.path != "/chat":
                self._plain(404, "no existe")
                return
            if "json" not in (self.headers.get("Content-Type") or ""):
                self._plain(415, "solo application/json")
                return
            try:
                length = int(self.headers.get("Content-Length") or "-1")
            except ValueError:
                length = -1
            if not 0 < length <= cfg.max_body_bytes:
                self._plain(413, f"cuerpo de 1 a {cfg.max_body_bytes} bytes")
                return
            try:
                req = parse_request(json.loads(self.rfile.read(length)), cfg)
            except (ValueError, BadRequestError) as e:
                self._plain(400, str(e) if isinstance(e, BadRequestError) else "JSON inválido")
                return
            if not busy.acquire(blocking=False):
                self._plain(429, "el copiloto está respondiendo otra pregunta")
                return
            try:
                self.send_response(200)
                self.send_header("Content-Type", "application/x-ndjson; charset=utf-8")
                self.send_header("Cache-Control", "no-store")
                self.send_header("Connection", "close")
                self.end_headers()
                tools = tools_for(cfg, self.headers.get("X-Cfds-Cookie"))
                for event in answer(req, cfg, client, tools, llm.banned):
                    line = json.dumps(event, ensure_ascii=False).encode() + b"\n"
                    self.wfile.write(line)
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError):
                pass
            finally:
                busy.release()
                self.close_connection = True

    return ThreadingHTTPServer((cfg.host, cfg.port if port is None else port), Handler)
