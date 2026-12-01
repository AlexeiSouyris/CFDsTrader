"""Cliente mínimo de Ollama local para el brief y el copiloto (#1122, #1124).

- Solo `http://127.0.0.1` o `localhost` (lo valida `config.py`); sin proxies del sistema.
- El transporte se inyecta: los tests usan uno falso y nunca llaman al modelo.
- Qwen3 a veces deja `<think>…</think>` aunque se le pida no pensar: se quita.

API (github.com/ollama/ollama/blob/main/docs/api.md): `POST /api/chat` y `GET /api/tags`.
"""

import json
import re
import urllib.request
from collections.abc import Iterator, Sequence
from typing import Any, Protocol

from cfds_intel.llm.config import LlmConfig

_THINK = re.compile(r"<think>.*?</think>|</?think>", re.DOTALL)


class OllamaError(RuntimeError):
    """Ollama no responde o respondió algo inesperado."""


class Transport(Protocol):
    def post(self, url: str, body: dict[str, Any], timeout: int) -> dict[str, Any]: ...
    def post_lines(
        self, url: str, body: dict[str, Any], timeout: int
    ) -> Iterator[dict[str, Any]]: ...
    def get(self, url: str, timeout: int) -> dict[str, Any]: ...


class UrllibTransport:
    """HTTP a localhost con la biblioteca estándar, sin proxies."""

    def __init__(self) -> None:
        self._opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def _request(self, url: str, body: dict[str, Any] | None) -> urllib.request.Request:
        if not url.startswith(("http://127.0.0.1", "http://localhost")):
            raise OllamaError(f"solo localhost: {url!r}")
        data = None if body is None else json.dumps(body).encode()
        headers = {"Content-Type": "application/json"} if body is not None else {}
        return urllib.request.Request(url, data=data, headers=headers)  # noqa: S310 (localhost)

    def post(self, url: str, body: dict[str, Any], timeout: int) -> dict[str, Any]:
        with self._opener.open(self._request(url, body), timeout=timeout) as resp:
            out: dict[str, Any] = json.loads(resp.read())
            return out

    def post_lines(self, url: str, body: dict[str, Any], timeout: int) -> Iterator[dict[str, Any]]:
        with self._opener.open(self._request(url, body), timeout=timeout) as resp:
            for line in resp:
                if line.strip():
                    yield json.loads(line)

    def get(self, url: str, timeout: int) -> dict[str, Any]:
        with self._opener.open(self._request(url, None), timeout=timeout) as resp:
            out: dict[str, Any] = json.loads(resp.read())
            return out


def strip_think(text: str) -> str:
    return _THINK.sub("", text).strip()


class Ollama:
    def __init__(self, cfg: LlmConfig, transport: Transport | None = None) -> None:
        self.cfg = cfg
        self.transport: Transport = transport or UrllibTransport()

    def _body(
        self,
        messages: Sequence[dict[str, Any]],
        *,
        stream: bool,
        seed: int | None = None,
        tools: Sequence[dict[str, Any]] | None = None,
    ) -> dict[str, Any]:
        msgs = [dict(m) for m in messages]
        if self.cfg.no_think:
            for m in reversed(msgs):
                if m.get("role") == "user":
                    m["content"] = f"{m['content']} /no_think"
                    break
        body: dict[str, Any] = {
            "model": self.cfg.model,
            "messages": msgs,
            "stream": stream,
            "keep_alive": self.cfg.keep_alive_secs,
            "options": {
                "temperature": self.cfg.temperature,
                "seed": self.cfg.seed if seed is None else seed,
                "num_ctx": self.cfg.num_ctx,
            },
        }
        if self.cfg.no_think:
            body["think"] = False
        if tools:
            body["tools"] = list(tools)
        return body

    def chat(
        self,
        messages: Sequence[dict[str, Any]],
        *,
        seed: int | None = None,
        tools: Sequence[dict[str, Any]] | None = None,
    ) -> dict[str, Any]:
        """Un pedido sin streaming → el mensaje de respuesta (`content` sin `<think>`)."""
        try:
            out = self.transport.post(
                f"{self.cfg.url}/api/chat",
                self._body(messages, stream=False, seed=seed, tools=tools),
                self.cfg.timeout_secs,
            )
        except (OSError, ValueError) as e:
            raise OllamaError(f"Ollama no respondió: {e}") from e
        msg = out.get("message")
        if not isinstance(msg, dict) or not isinstance(msg.get("content", ""), str):
            raise OllamaError("respuesta de Ollama sin message")
        msg = dict(msg)
        msg["content"] = strip_think(msg.get("content") or "")
        return msg

    def chat_stream(self, messages: Sequence[dict[str, Any]]) -> Iterator[str]:
        """Los pedazos de texto de la respuesta a medida que llegan."""
        in_think = False
        try:
            for chunk in self.transport.post_lines(
                f"{self.cfg.url}/api/chat",
                self._body(messages, stream=True),
                self.cfg.timeout_secs,
            ):
                piece = (chunk.get("message") or {}).get("content") or ""
                if "<think>" in piece:
                    in_think = True
                if in_think:
                    if "</think>" in piece:
                        in_think = False
                        piece = piece.split("</think>", 1)[1]
                    else:
                        continue
                piece = piece.replace("</think>", "")
                if piece:
                    yield piece
                if chunk.get("done"):
                    return
        except (OSError, ValueError) as e:
            raise OllamaError(f"Ollama no respondió: {e}") from e

    def digest(self) -> str | None:
        """Digest del modelo configurado según `GET /api/tags` (o `None` si no está)."""
        try:
            tags = self.transport.get(f"{self.cfg.url}/api/tags", self.cfg.timeout_secs)
        except (OSError, ValueError):
            return None
        for m in tags.get("models") or []:
            if isinstance(m, dict) and m.get("name") == self.cfg.model:
                d = m.get("digest")
                return d if isinstance(d, str) else None
        return None
