"""`[copilot]` de `config/llm.toml` (#1124). Todo local: el servicio escucha en 127.0.0.1 y solo
habla con Ollama y con el gateway locales, por rutas GET de una lista cerrada."""

import re
from dataclasses import dataclass
from typing import Any

from cfds_intel.llm.config import LlmConfigError, int_in, local_url

NAME = re.compile(r"^[a-z][a-z0-9_]{0,31}$")
PATH = re.compile(r"^/api/v1/[a-z0-9_/-]{1,80}$")


@dataclass(frozen=True)
class Tool:
    name: str
    path: str
    description: str
    # nombre del parámetro → expresión regular que tiene que cumplir el valor entero
    params: dict[str, re.Pattern[str]]


@dataclass(frozen=True)
class CopilotConfig:
    host: str
    port: int
    gateway_url: str
    tool_timeout_secs: int
    tool_max_chars: int
    max_tool_rounds: int
    max_question_chars: int
    max_history: int
    max_body_bytes: int
    refuse_orders: tuple[re.Pattern[str], ...]
    refuse_advice: tuple[re.Pattern[str], ...]
    refusal: str
    tools: tuple[Tool, ...]


def _patterns(c: dict[str, Any], key: str) -> tuple[re.Pattern[str], ...]:
    v = c.get(key)
    if not isinstance(v, list) or not v or not all(isinstance(p, str) for p in v):
        raise LlmConfigError(f"copilot.{key} tiene que ser una lista de expresiones regulares")
    try:
        return tuple(re.compile(p, re.IGNORECASE) for p in v)
    except re.error as e:
        raise LlmConfigError(f"copilot.{key}: expresión inválida: {e}") from e


def _tool(t: object) -> Tool:
    if not isinstance(t, dict):
        raise LlmConfigError("cada [[copilot.tool]] tiene que ser una tabla")
    name, path, desc = t.get("name"), t.get("path"), t.get("description")
    if not isinstance(name, str) or not NAME.match(name) or name == "pantalla":
        raise LlmConfigError(f"copilot.tool.name inválido: {name!r}")
    if not isinstance(path, str) or not PATH.match(path) or ".." in path:
        raise LlmConfigError(f"copilot.tool.path inválido: {path!r}")
    if not isinstance(desc, str) or not desc.strip():
        raise LlmConfigError(f"copilot.tool {name}: falta description")
    raw = t.get("params", {})
    if not isinstance(raw, dict) or not all(
        isinstance(k, str) and NAME.match(k) and isinstance(v, str) for k, v in raw.items()
    ):
        raise LlmConfigError(f"copilot.tool {name}: params es nombre → expresión regular")
    try:
        params = {k: re.compile(v) for k, v in raw.items()}
    except re.error as e:
        raise LlmConfigError(f"copilot.tool {name}: expresión inválida: {e}") from e
    return Tool(name, path, desc, params)


def copilot_config(raw: dict[str, Any]) -> CopilotConfig:
    c = raw.get("copilot")
    if not isinstance(c, dict):
        raise LlmConfigError("falta [copilot] en config/llm.toml")
    bind = c.get("bind")
    host, _, port = str(bind).rpartition(":")
    if host != "127.0.0.1" or not port.isdigit() or not 1024 <= int(port) <= 65535:
        raise LlmConfigError(f"copilot.bind tiene que ser 127.0.0.1:<puerto>: {bind!r}")
    tools = tuple(_tool(t) for t in c.get("tool", []))
    if not tools or len({t.name for t in tools}) != len(tools):
        raise LlmConfigError("copilot.tool: al menos una, sin nombres repetidos")
    refusal = c.get("refusal")
    if not isinstance(refusal, str) or not refusal.strip():
        raise LlmConfigError("copilot.refusal tiene que ser un texto")
    return CopilotConfig(
        host=host,
        port=int(port),
        gateway_url=local_url(c.get("gateway_url"), "copilot.gateway_url"),
        tool_timeout_secs=int_in(c, "tool_timeout_secs", 1, 120),
        tool_max_chars=int_in(c, "tool_max_chars", 200, 50_000),
        max_tool_rounds=int_in(c, "max_tool_rounds", 0, 10),
        max_question_chars=int_in(c, "max_question_chars", 10, 10_000),
        max_history=int_in(c, "max_history", 0, 50),
        max_body_bytes=int_in(c, "max_body_bytes", 1024, 1_000_000),
        refuse_orders=_patterns(c, "refuse_orders"),
        refuse_advice=_patterns(c, "refuse_advice"),
        refusal=refusal,
        tools=tools,
    )
