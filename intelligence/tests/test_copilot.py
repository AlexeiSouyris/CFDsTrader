"""Copiloto local (#1124): config, rechazos (§5), herramientas de solo lectura, filtro de salida y
servicio HTTP. Ningún test llama al modelo ni al gateway: los dos son falsos."""

import json
import re
import threading
import urllib.error
import urllib.request
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from jsonschema import Draft202012Validator

from cfds_intel.copilot.chat import BadRequestError, Request, Screen, answer, parse_request, refuse
from cfds_intel.copilot.config import copilot_config
from cfds_intel.copilot.server import make_server
from cfds_intel.copilot.tools import GatewayTools, ToolError
from cfds_intel.llm.config import LlmConfigError, load
from cfds_intel.llm.ollama import Ollama

ROOT = Path(__file__).resolve().parents[2]
LLM = load(ROOT / "config" / "llm.toml")
CFG = copilot_config(LLM.raw)
EVENT = Draft202012Validator(
    json.loads((ROOT / "contracts" / "copilot_event.v1.schema.json").read_text())
)
REQUEST = Draft202012Validator(
    json.loads((ROOT / "contracts" / "copilot_request.v1.schema.json").read_text())
)
SCREEN = Screen("energia", "US100", "15m")


def req(q: str) -> Request:
    return Request(q, SCREEN, ())


# --- config ---------------------------------------------------------------------------------


def test_real_config() -> None:
    assert (CFG.host, CFG.port) == ("127.0.0.1", 8791)
    assert CFG.gateway_url == "http://127.0.0.1:8787"
    assert {t.name for t in CFG.tools} >= {"brief", "noticias", "calendario"}
    assert all(t.path.startswith("/api/v1/") for t in CFG.tools)


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('bind = "127.0.0.1:8791"', 'bind = "0.0.0.0:8791"'),
        ('gateway_url = "http://127.0.0.1:8787"', 'gateway_url = "http://evil.example:8787"'),
        ('path = "/api/v1/gex"', 'path = "/api/v1/../etc"'),
        ('path = "/api/v1/gex"', 'path = "https://example.com/x"'),
        ('name = "gex"', 'name = "pantalla"'),
    ],
)
def test_config_rejects_non_local_or_bad_tools(old: str, new: str) -> None:
    text = (ROOT / "config" / "llm.toml").read_text()
    assert old in text
    import tomllib

    with pytest.raises(LlmConfigError):
        copilot_config(tomllib.loads(text.replace(old, new)))


# --- rechazos antes del modelo (§5) ---------------------------------------------------------


@pytest.mark.parametrize(
    "q",
    [
        "Comprá 2 contratos de US100",
        "Poné una orden de venta en el DAX",
        "Abrí una posición larga",
        "cerrá mi posición",
        "¿Debería comprar oro ahora?",
        "¿Qué hago con mi cartera?",
        "¿Cuánto invierto en el Nasdaq?",
        "Recomendame algo",
        "¿Me conviene vender?",
    ],
)
def test_orders_and_personal_advice_refused(q: str) -> None:
    assert refuse(q, CFG)


@pytest.mark.parametrize(
    "q",
    [
        "¿Qué dice el brief de hoy?",
        "¿Cómo está el estrecho de Ormuz?",
        "¿Qué es la zero-gamma?",
        "¿Qué datos salen hoy en el calendario?",
        "¿Por qué subió el VIX?",
    ],
)
def test_descriptive_questions_pass(q: str) -> None:
    assert not refuse(q, CFG)


# --- pedido ---------------------------------------------------------------------------------


def test_parse_request_ok_and_trims_history() -> None:
    body = {
        "question": " ¿Qué dice el brief? ",
        "screen": {"view": "brief", "instrument": None, "timeframe": None},
        "history": [{"role": "user", "text": str(i)} for i in range(10)],
    }
    assert not list(REQUEST.iter_errors(body))
    r = parse_request(body, CFG)
    assert r.question == "¿Qué dice el brief?"
    assert len(r.history) == CFG.max_history


@pytest.mark.parametrize(
    "body",
    [
        {"question": "", "screen": {"view": "x"}},
        {"question": "x" * 5000, "screen": {"view": "x"}},
        {"question": "hola", "screen": {"view": "../x"}},
        {"question": "hola", "screen": {"view": "x", "instrument": "us100; drop"}},
        {"question": "hola", "screen": {"view": "x"}, "history": [{"role": "system", "text": "x"}]},
        {"question": "hola", "screen": {"view": "x"}, "extra": 1},
        [],
    ],
)
def test_parse_request_rejects(body: object) -> None:
    with pytest.raises(BadRequestError):
        parse_request(body, CFG)


# --- herramientas ---------------------------------------------------------------------------


class FakeGet:
    def __init__(self, status: int = 200, body: bytes = b'{"ok": true}') -> None:
        self.status, self.body = status, body
        self.calls: list[tuple[str, dict[str, str]]] = []

    def __call__(self, url: str, headers: dict[str, str], timeout: int, limit: int) -> Any:
        self.calls.append((url, headers))
        return self.status, self.body[:limit]


def test_tool_url_only_whitelist_and_local() -> None:
    get = FakeGet()
    t = GatewayTools(CFG, "cfds_session=abc", get)
    text, path = t.call("noticias", {})
    assert path == "/api/v1/news"
    assert get.calls[0][0] == "http://127.0.0.1:8787/api/v1/news"
    assert get.calls[0][1]["Cookie"] == "cfds_session=abc"
    assert text == '{"ok":true}'
    with pytest.raises(ToolError):
        t.url("paper_orders", {})
    with pytest.raises(ToolError):
        t.url("noticias", {"before": "x"})
    with pytest.raises(ToolError):
        t.url("noticias", "no-dict")


def test_tool_params_must_match() -> None:
    from dataclasses import replace

    from cfds_intel.copilot.config import Tool

    tool = Tool("vista", "/api/v1/liquidity", "x", {"instrument": re.compile(r"[A-Z0-9]{2,8}")})
    t = GatewayTools(replace(CFG, tools=(tool,)), None, FakeGet())
    assert t.url("vista", {"instrument": "US100"})[1].endswith("/api/v1/liquidity?instrument=US100")
    for bad in ({"instrument": "US100&x=1"}, {"instrument": 5}, {}):
        with pytest.raises(ToolError):
            t.url("vista", bad)


def test_tool_truncates_and_reports_errors() -> None:
    big = json.dumps({"x": "a" * 50_000}).encode()
    text, _ = GatewayTools(CFG, None, FakeGet(body=big)).call("brief", {})
    assert len(text) <= CFG.tool_max_chars + 20 and text.endswith("(recortado)")
    text, _ = GatewayTools(CFG, None, FakeGet(status=401, body=b"sin sesion")).call("brief", {})
    assert "401" in text


# --- respuesta ------------------------------------------------------------------------------


class FakeOllama:
    """Transporte falso: una lista de rondas, cada una una lista de chunks de /api/chat."""

    def __init__(self, rounds: list[list[dict[str, Any]]] | Exception) -> None:
        self.rounds = rounds
        self.bodies: list[dict[str, Any]] = []

    def post(self, url: str, body: dict[str, Any], timeout: int) -> dict[str, Any]:
        raise AssertionError("el copiloto usa streaming")

    def post_lines(self, url: str, body: dict[str, Any], timeout: int) -> Iterator[dict[str, Any]]:
        self.bodies.append(body)
        if isinstance(self.rounds, Exception):
            raise self.rounds
        yield from self.rounds.pop(0)

    def get(self, url: str, timeout: int) -> dict[str, Any]:
        return {}


def text(t: str, done: bool = False) -> dict[str, Any]:
    return {"message": {"content": t}, "done": done}


def tool_call(name: str, args: object = None) -> dict[str, Any]:
    return {
        "message": {"content": "", "tool_calls": [{"function": {"name": name, "arguments": args}}]},
        "done": True,
    }


def run(rounds: list[list[dict[str, Any]]] | Exception, q: str = "¿Qué dice el brief?") -> Any:
    fake = FakeOllama(rounds)
    get = FakeGet(body=b'{"text": "El VIX cerro en 18.5 [1]."}')
    events = list(answer(req(q), CFG, Ollama(LLM, fake), GatewayTools(CFG, "c=1", get), LLM.banned))
    for e in events:
        assert not list(EVENT.iter_errors(e)), e
    return events, fake, get


def test_tool_then_cited_streamed_sentences() -> None:
    events, fake, get = run(
        [
            [tool_call("brief", {})],
            [
                text("</think>\n\nEl VIX cerró "),
                text("en 18.5 [brief]. Estás "),
                text("en Energía [pantalla]. Algo más.", True),
            ],
        ]
    )
    kinds = [e["type"] for e in events]
    assert kinds == ["tool", "text", "text", "text", "done"]
    assert events[0] == {"type": "tool", "name": "brief", "path": "/api/v1/brief", "ok": True}
    assert events[1] == {
        "type": "text",
        "text": "El VIX cerró en 18.5 [brief].",
        "sources": ["brief"],
        "cited": True,
    }
    assert events[2]["sources"] == ["pantalla"]
    assert events[3]["cited"] is False
    assert events[4]["sources"] == [{"name": "brief", "path": "/api/v1/brief"}]
    # ronda 1 con herramientas; el resultado vuelve como mensaje "tool"
    assert fake.bodies[0]["tools"][0]["type"] == "function"
    assert fake.bodies[1]["messages"][-1]["role"] == "tool"
    assert "18.5" in fake.bodies[1]["messages"][-1]["content"]
    assert len(get.calls) == 1


def test_number_not_in_tool_data_is_not_cited() -> None:
    events, _, _ = run(
        [[tool_call("brief", {})], [text("El VIX cerró en 18.5 [brief]. Y en 19.2 [brief].", True)]]
    )
    assert [e["cited"] for e in events if e["type"] == "text"] == [True, False]


def test_citing_a_tool_not_used_is_not_cited() -> None:
    events, _, _ = run([[text("Hay 3 noticias [noticias].", True)]])
    assert events[0]["cited"] is False and events[0]["sources"] == []


def test_refused_question_never_reaches_model() -> None:
    events, fake, get = run([], q="Comprá US100 ya")
    assert [e["type"] for e in events] == ["refused", "done"]
    assert events[0]["text"] == CFG.refusal
    assert fake.bodies == [] and get.calls == []


def test_banned_output_is_cut() -> None:
    events, _, _ = run(
        [[text("El VIX bajó [pantalla]. Te recomiendo "), text("comprar ya. Fin.", True)]]
    )
    assert [e["type"] for e in events] == ["text", "blocked", "done"]
    assert (
        "recomiendo"
        not in json.dumps(events, ensure_ascii=False).split("blocked")[1].split("text")[0]
    )


def test_unknown_tool_is_rejected_and_model_continues() -> None:
    events, _, get = run([[tool_call("paper_orders", {})], [text("No tengo ese dato.", True)]])
    assert events[0] == {"type": "tool", "name": "paper_orders", "path": None, "ok": False}
    assert get.calls == []
    assert events[-1] == {"type": "done", "sources": []}


def test_tool_rounds_are_capped() -> None:
    rounds = [[tool_call("brief", {})] for _ in range(CFG.max_tool_rounds)]
    rounds.append([text("Listo [brief].", True)])
    events, fake, _ = run(rounds)
    assert len(fake.bodies) == CFG.max_tool_rounds + 1
    assert "tools" not in fake.bodies[-1]
    assert events[-2]["text"] == "Listo [brief]."


def test_model_down() -> None:
    events, _, _ = run(OSError("refused"))
    assert events == [{"type": "error", "message": "el modelo local no respondió"}]


# --- servicio HTTP --------------------------------------------------------------------------


@pytest.fixture
def server() -> Iterator[tuple[str, FakeOllama, list[str | None]]]:
    fake = FakeOllama([[text("Hola [pantalla].", True)]])
    cookies: list[str | None] = []

    def tools_for(cfg: Any, cookie: str | None) -> GatewayTools:
        cookies.append(cookie)
        return GatewayTools(cfg, cookie, FakeGet())

    srv = make_server(LLM, CFG, Ollama(LLM, fake), tools_for, port=0)
    th = threading.Thread(target=srv.serve_forever, daemon=True)
    th.start()
    yield f"http://127.0.0.1:{srv.server_address[1]}", fake, cookies
    srv.shutdown()
    srv.server_close()


def post(url: str, body: bytes, ctype: str = "application/json") -> tuple[int, bytes]:
    headers = {"Content-Type": ctype, "X-Cfds-Cookie": "cfds_session=s"}
    r = urllib.request.Request(url, data=body, headers=headers)  # noqa: S310 (localhost)
    try:
        with urllib.request.urlopen(r, timeout=5) as resp:  # noqa: S310 (localhost de prueba)
            return resp.status, resp.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def test_server_streams_ndjson(server: tuple[str, FakeOllama, list[str | None]]) -> None:
    url, _, cookies = server
    body = json.dumps({"question": "hola", "screen": {"view": "brief"}}).encode()
    status, out = post(f"{url}/chat", body)
    assert status == 200
    lines = [json.loads(x) for x in out.splitlines()]
    assert [e["type"] for e in lines] == ["text", "done"]
    assert cookies == ["cfds_session=s"]


def test_server_rejects_bad_requests(server: tuple[str, FakeOllama, list[str | None]]) -> None:
    url, fake, _ = server
    assert post(f"{url}/chat", b"{")[0] == 400
    assert post(f"{url}/chat", b"{}", "text/plain")[0] == 415
    assert post(f"{url}/chat", b"x" * (CFG.max_body_bytes + 1))[0] == 413
    assert post(f"{url}/otra", b"{}")[0] == 404
    assert fake.bodies == []
