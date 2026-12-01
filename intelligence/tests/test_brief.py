"""Brief diario (#1122): config, validación, armado con un Ollama falso y contrato.

Ningún test llama al modelo: el transporte de Ollama es falso.
"""

import json
from collections.abc import Iterator
from dataclasses import replace
from datetime import UTC, date, datetime
from pathlib import Path
from typing import Any

import pytest
from jsonschema import Draft202012Validator, FormatChecker

from cfds_intel.brief.facts import Fact, brief_config, load_brief_config, num, pct_change
from cfds_intel.brief.generate import compose, template_text
from cfds_intel.brief.validate import numbers, validate
from cfds_intel.llm.config import LlmConfigError, banned_hits, load, load_config
from cfds_intel.llm.ollama import Ollama, OllamaError, strip_think

ROOT = Path(__file__).resolve().parents[2]
LLM = load(ROOT / "config" / "llm.toml")
CFG = load_brief_config(LLM.raw, ROOT / "config" / "chokepoints.toml")
SCHEMA = Draft202012Validator(
    json.loads((ROOT / "contracts" / "daily_brief.v1.schema.json").read_text()),
    format_checker=FormatChecker(),
)
NOW = datetime(2026, 12, 1, 6, 0, tzinfo=UTC)
FACTS = [
    Fact(
        "overnight",
        "US100: cierre 26737.35 (vela cerrada a las 27-11 18:00 UTC) y cierre 27041.45 "
        "(vela cerrada a las 30-11 21:00 UTC), variación +1.14 %.",
        "candles",
        "US100/15m/2026-11-30T20:45:00+00:00",
        NOW,
    ),
    Fact(
        "calendar",
        "Hoy a las 10:00 UTC, EU: CPI Flash Estimate y/y (impacto medio); previsión 3.8%, "
        "anterior 4.0%.",
        "economic_events",
        "EU/CPI/2026-12-01T10:00:00+00:00",
        NOW,
    ),
    Fact(
        "vix",
        "VIX: cierre 23.81 el 27-11-2026 (anterior 26.8 el 26-11-2026).",
        "vix_daily",
        "x",
        NOW,
    ),
]
TEXTS = [f.text for f in FACTS]
GOOD = (
    "El US100 pasó de 26737.35 a 27041.45, una variación de +1.14 % [1]. "
    "Hoy a las 10:00 UTC sale el IPC preliminar de la eurozona, con previsión de 3,8% [2].\n\n"
    "El VIX cerró en 23.81 el 27-11-2026 [3]."
)


def check(text: str) -> list[str]:
    return validate(text, TEXTS, LLM.banned, max_chars=3000, min_sentences=3)


# --- config ---------------------------------------------------------------------------------


def test_real_config_loads() -> None:
    assert LLM.model == "hf.co/Qwen/Qwen3-8B-GGUF:Q4_K_M"
    assert LLM.url == "http://127.0.0.1:11434"
    assert CFG.chokepoint_names["chokepoint6"] == "Estrecho de Ormuz"
    assert set(CFG.panels) >= {"overnight", "calendar"}


@pytest.mark.parametrize(
    "url", ["http://10.0.0.2:11434", "https://127.0.0.1:11434", "http://example.com", 5]
)
def test_ollama_only_localhost(url: object) -> None:
    text = (
        (ROOT / "config" / "llm.toml")
        .read_text()
        .replace('url = "http://127.0.0.1:11434"', f"url = {json.dumps(url)}")
    )
    with pytest.raises(LlmConfigError):
        load_config(text)


def test_bad_regex_rejected() -> None:
    text = (ROOT / "config" / "llm.toml").read_text().replace("'\\bcomprá\\b',", "'(',")
    with pytest.raises(LlmConfigError):
        load_config(text)


def test_brief_panels_must_cover_kinds() -> None:
    raw = json.loads(json.dumps(LLM.raw))
    del raw["brief"]["panels"]["vix"]
    with pytest.raises(LlmConfigError):
        brief_config(raw, "")


# --- frases prohibidas (§5) -----------------------------------------------------------------


@pytest.mark.parametrize(
    "text",
    [
        "Comprá US100 ahora.",
        "Vendé el DAX.",
        "Te recomiendo esperar.",
        "Es una ganancia garantizada.",
        "Seguro que sube.",
        "El índice va a subir.",
        "Deberías cerrar.",
        "Abrí una posición larga.",
        "Hay una señal de compra.",
        "Es momento de vender.",
    ],
)
def test_banned_phrases_caught(text: str) -> None:
    assert banned_hits(text, LLM.banned)


@pytest.mark.parametrize(
    "text",
    [
        "El BCE mantiene la compra de bonos.",
        "Hoy salen las ventas minoristas.",
        "La Fed publicó su comunicado.",
        "Las compras netas subieron.",
    ],
)
def test_banned_phrases_allow_descriptions(text: str) -> None:
    assert banned_hits(text, LLM.banned) == []


# --- validación -----------------------------------------------------------------------------


def test_good_text_passes() -> None:
    assert check(GOOD) == []


def test_template_always_passes() -> None:
    assert check(template_text(FACTS)) == []


def test_sentence_without_citation_rejected() -> None:
    errors = check(GOOD + " Los mercados siguen atentos.")
    assert any("sin cita" in e for e in errors)


def test_uncited_sentence_in_the_middle_rejected() -> None:
    bad = GOOD.replace("+1.14 % [1]. ", "+1.14 %. Todo tranquilo [1]. ")
    assert any("sin cita" in e for e in check(bad))


def test_invented_number_rejected() -> None:
    bad = GOOD.replace("23.81", "24.1")
    assert any("24.1" in e for e in check(bad))


def test_number_from_other_fact_rejected() -> None:
    # 23.81 es del hecho [3], no del [2].
    bad = GOOD.replace("3,8% [2]", "3,8% y VIX 23.81 [2]")
    assert any("23.81" in e for e in check(bad))


def test_arithmetic_rejected() -> None:
    # 27041.45 - 26737.35 = 304.1: una cuenta que no está en los hechos.
    bad = GOOD.replace("una variación de +1.14 %", "una suba de 304.1 puntos")
    assert any("304.1" in e for e in check(bad))


def test_unknown_citation_rejected() -> None:
    assert any("no existe" in e for e in check(GOOD.replace("[3]", "[9]")))


def test_banned_phrase_rejected() -> None:
    assert any("prohibida" in e for e in check(GOOD + " Comprá ya [1]."))


def test_markdown_rejected() -> None:
    assert any("viñetas" in e for e in check("- " + GOOD))


def test_too_long_and_too_few() -> None:
    errors = validate(GOOD, TEXTS, LLM.banned, max_chars=50, min_sentences=5)
    assert any("largo" in e for e in errors)
    assert any("mínimo 5" in e for e in errors)


def test_numbers_normalized() -> None:
    assert numbers("+0,47 % a las 05:45 [3]") == numbers("0.47 05 45")
    assert numbers("US100 y DE40") == set()


def test_pct_change_and_num() -> None:
    from decimal import Decimal

    assert pct_change(Decimal("26737.35"), Decimal("27041.45")) == Decimal("1.14")
    assert num(Decimal("23.810000")) == "23.81"
    assert num(Decimal("20000")) == "20000"


# --- armado con Ollama falso ----------------------------------------------------------------


class FakeTransport:
    def __init__(self, answers: list[str | Exception]) -> None:
        self.answers = answers
        self.bodies: list[dict[str, Any]] = []

    def post(self, url: str, body: dict[str, Any], timeout: int) -> dict[str, Any]:
        assert url == "http://127.0.0.1:11434/api/chat"
        self.bodies.append(body)
        a = self.answers.pop(0)
        if isinstance(a, Exception):
            raise a
        return {"message": {"role": "assistant", "content": a}}

    def post_lines(self, url: str, body: dict[str, Any], timeout: int) -> Iterator[dict[str, Any]]:
        self.bodies.append(body)
        for a in self.answers:
            yield {"message": {"content": a}, "done": False}
        yield {"message": {"content": ""}, "done": True}

    def get(self, url: str, timeout: int) -> dict[str, Any]:
        return {"models": [{"name": LLM.model, "digest": "d" * 64}]}


def test_compose_retries_then_passes() -> None:
    t = FakeTransport(["<think>x</think>Sin citas.", f"</think>\n\n{GOOD}"])
    doc = compose(NOW.date(), NOW, FACTS, LLM, CFG, Ollama(LLM, t))
    assert doc["generator"] == "llm"
    assert doc["attempts"] == 2
    assert doc["text"] == GOOD
    assert len(doc["rejected"]) == 1
    assert doc["model"] == {"name": LLM.model, "digest": "d" * 64}
    # Qwen3 sin pensar; otra semilla y los errores en el segundo intento.
    assert t.bodies[0]["think"] is False
    assert t.bodies[0]["messages"][-1]["content"].endswith("/no_think")
    assert t.bodies[1]["options"]["seed"] == LLM.seed + 1
    assert "no cumple" in t.bodies[1]["messages"][-1]["content"]
    assert not list(SCHEMA.iter_errors(doc))


def test_compose_falls_back_to_template() -> None:
    t = FakeTransport(["Comprá ya [1]."] * CFG.max_attempts)
    doc = compose(NOW.date(), NOW, FACTS, LLM, CFG, Ollama(LLM, t))
    assert doc["generator"] == "plantilla"
    assert doc["model"] is None
    assert doc["text"] == template_text(FACTS)
    assert len(doc["rejected"]) == CFG.max_attempts
    assert not list(SCHEMA.iter_errors(doc))


def test_compose_without_ollama() -> None:
    t = FakeTransport([OSError("connection refused")])
    doc = compose(NOW.date(), NOW, FACTS, LLM, CFG, Ollama(LLM, t))
    assert doc["generator"] == "plantilla"
    assert "Ollama" in doc["rejected"][0]["errors"][0]
    assert not list(SCHEMA.iter_errors(doc))


def test_compose_no_facts_no_model_call() -> None:
    t = FakeTransport([])
    doc = compose(date(2026, 12, 1), NOW, [], LLM, CFG, Ollama(LLM, t))
    assert doc["generator"] == "plantilla" and doc["facts"] == [] and t.bodies == []
    assert not list(SCHEMA.iter_errors(doc))


def test_fact_links_to_panel() -> None:
    doc = compose(NOW.date(), NOW, FACTS, LLM, CFG, None)
    assert [f["panel"] for f in doc["facts"]] == [
        CFG.panels["overnight"],
        CFG.panels["calendar"],
        CFG.panels["vix"],
    ]
    assert [f["n"] for f in doc["facts"]] == [1, 2, 3]


# --- cliente --------------------------------------------------------------------------------


def test_strip_think() -> None:
    assert strip_think("<think>\nplan\n</think>\n\nHola") == "Hola"
    assert strip_think("</think>\n\nHola") == "Hola"


def test_stream_drops_think() -> None:
    t = FakeTransport(["<think>", "plan", "</think>Ho", "la"])
    assert "".join(Ollama(LLM, t).chat_stream([{"role": "user", "content": "x"}])) == "Hola"


def test_ollama_error_wrapped() -> None:
    t = FakeTransport([ValueError("bad json")])
    with pytest.raises(OllamaError):
        Ollama(LLM, t).chat([{"role": "user", "content": "x"}])


def test_think_flag_off_when_configured() -> None:
    t = FakeTransport(["ok"])
    Ollama(replace(LLM, no_think=False), t).chat([{"role": "user", "content": "x"}])
    assert "think" not in t.bodies[0]
    assert t.bodies[0]["messages"][0]["content"] == "x"
