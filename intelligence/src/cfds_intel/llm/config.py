"""`config/llm.toml`: modelo local (Ollama) y reglas de texto del brief y el copiloto (#1122).

Se valida al cargar: Ollama solo en `http://127.0.0.1` o `localhost`, números en rango y cada
frase prohibida una expresión regular válida.
"""

import re
import tomllib
import urllib.parse
from dataclasses import dataclass
from pathlib import Path
from typing import Any

LOCAL_HOSTS = frozenset({"127.0.0.1", "localhost"})
DEFAULT_PATH = Path(__file__).resolve().parents[4] / "config" / "llm.toml"


class LlmConfigError(ValueError):
    """`config/llm.toml` inválido: no se arranca."""


@dataclass(frozen=True)
class LlmConfig:
    url: str
    timeout_secs: int
    model: str
    temperature: float
    seed: int
    num_ctx: int
    keep_alive_secs: int
    no_think: bool
    banned: tuple[re.Pattern[str], ...]
    # Tablas propias de cada uso ([brief], [copilot]), validadas por quien las usa.
    raw: dict[str, Any]


def local_url(url: object, what: str) -> str:
    """`url` si es `http://127.0.0.1|localhost[:puerto]`; si no, error."""
    parsed = urllib.parse.urlparse(url) if isinstance(url, str) else None
    if (
        parsed is None
        or parsed.scheme != "http"
        or parsed.hostname not in LOCAL_HOSTS
        or parsed.path not in ("", "/")
        or parsed.query
        or parsed.username
    ):
        raise LlmConfigError(f"{what} tiene que ser http://127.0.0.1 o localhost: {url!r}")
    return str(url).rstrip("/")


def int_in(table: dict[str, Any], key: str, low: int, high: int) -> int:
    v = table.get(key)
    if not isinstance(v, int) or isinstance(v, bool) or not low <= v <= high:
        raise LlmConfigError(f"{key} tiene que ser un entero entre {low} y {high}")
    return v


def load_config(text: str) -> LlmConfig:
    raw = tomllib.loads(text)
    o, m, g, s = (raw.get(k, {}) for k in ("ollama", "model", "generation", "safety"))
    model = m.get("name")
    if not isinstance(model, str) or not model.strip():
        raise LlmConfigError("model.name tiene que ser un texto")
    temp = g.get("temperature")
    if not isinstance(temp, int | float) or isinstance(temp, bool) or not 0 <= temp <= 1:
        raise LlmConfigError("generation.temperature tiene que estar entre 0 y 1")
    if not isinstance(g.get("no_think"), bool):
        raise LlmConfigError("generation.no_think tiene que ser true o false")
    banned = s.get("banned")
    if not isinstance(banned, list) or not banned or not all(isinstance(b, str) for b in banned):
        raise LlmConfigError("safety.banned tiene que ser una lista de expresiones regulares")
    try:
        patterns = tuple(re.compile(b, re.IGNORECASE) for b in banned)
    except re.error as e:
        raise LlmConfigError(f"safety.banned: expresión inválida: {e}") from e
    return LlmConfig(
        url=local_url(o.get("url"), "ollama.url"),
        timeout_secs=int_in(o, "timeout_secs", 1, 1800),
        model=model,
        temperature=float(temp),
        seed=int_in(g, "seed", 0, 2**31 - 1),
        num_ctx=int_in(g, "num_ctx", 512, 131072),
        keep_alive_secs=int_in(g, "keep_alive_secs", 0, 86400),
        no_think=g["no_think"],
        banned=patterns,
        raw=raw,
    )


def load(path: Path = DEFAULT_PATH) -> LlmConfig:
    return load_config(path.read_text(encoding="utf-8"))


def banned_hits(text: str, banned: tuple[re.Pattern[str], ...]) -> list[str]:
    """Las frases prohibidas que aparecen en `text` (vacío si no hay ninguna)."""
    return [m.group(0) for p in banned if (m := p.search(text))]
