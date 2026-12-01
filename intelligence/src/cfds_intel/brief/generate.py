"""Arma el brief diario (#1122): hechos → texto del modelo local → validación → documento.

El modelo recibe solo la lista numerada de hechos. Si un intento no pasa la validación, el
siguiente recibe los errores y otra semilla. Si ninguno pasa (o Ollama no está), el brief se arma
con la **plantilla**: cada hecho tal cual, con su cita. Siempre hay brief, y nunca uno sin validar.
El documento es `contracts/daily_brief.v1`.
"""

import hashlib
from collections.abc import Sequence
from datetime import UTC, date, datetime
from typing import Any

from cfds_intel.brief.facts import BriefConfig, Fact
from cfds_intel.brief.validate import validate
from cfds_intel.llm.config import LlmConfig
from cfds_intel.llm.ollama import Ollama, OllamaError

PROMPT_VERSION = "1"
SYSTEM = """Sos el redactor de un resumen matinal de mercado, en español rioplatense neutro.
Reglas obligatorias:
1. Usá SOLO los hechos numerados que te doy. No agregues nada que no esté ahí: ni valoraciones
   ("contenida", "fuerte"), ni explicaciones de causas, ni frases generales de cierre.
2. Cada oración termina con la cita del hecho o los hechos que usa, como [3] o [2][5], justo
   antes del punto final. Ninguna oración sin cita.
3. Copiá cada número exactamente como está escrito en el hecho citado. No hagas cuentas, no
   redondees, no conviertas unidades, no escribas porcentajes ni diferencias que no estén.
4. Describí; no aconsejes. Nada de recomendaciones, órdenes, predicciones ni certezas: no uses
   "comprá", "vendé", "entrá", "deberías", "seguro que", "garantizado", "va a subir".
5. Texto corrido en 2 a 4 párrafos, sin títulos, sin viñetas, sin markdown, sin saludo ni
   despedida. Escribí "EE.UU." sin espacios. Máximo {max_chars} caracteres.
6. Agrupá: primero los movimientos nocturnos, después la agenda de hoy, y al final el contexto
   (bancos centrales, energía, pasos estrechos, volatilidad y tasas)."""
DISCLAIMER = (
    "Resumen descriptivo armado por un modelo local a partir de los datos citados. "
    "No es una recomendación ni asesoramiento de inversión."
)
PROMPT_SHA256 = hashlib.sha256(SYSTEM.encode()).hexdigest()


def numbered(facts: Sequence[Fact]) -> str:
    return "\n".join(f"[{i}] {f.text}" for i, f in enumerate(facts, 1))


def template_text(facts: Sequence[Fact]) -> str:
    """Brief sin modelo: cada hecho con su cita. Siempre pasa la validación."""
    lines = [f"{f.text.rstrip('.')} [{i}]." for i, f in enumerate(facts, 1)]
    return "\n".join(lines)


def compose(
    day: date,
    now: datetime,
    facts: Sequence[Fact],
    llm: LlmConfig,
    cfg: BriefConfig,
    client: Ollama | None,
) -> dict[str, Any]:
    """El documento `daily_brief.v1` del día `day`, armado a la hora `now`."""
    texts = [f.text for f in facts]
    rejected: list[dict[str, Any]] = []
    text: str | None = None
    attempts = 0
    digest: str | None = None
    if client is not None and facts:
        digest = client.digest()
        messages: list[dict[str, Any]] = [
            {"role": "system", "content": SYSTEM.format(max_chars=cfg.max_chars)},
            {
                "role": "user",
                "content": f"Fecha del resumen: {day.isoformat()} (UTC).\nHechos:\n"
                f"{numbered(facts)}\n\nEscribí el resumen.",
            },
        ]
        for attempt in range(1, cfg.max_attempts + 1):
            attempts = attempt
            try:
                answer = client.chat(messages, seed=llm.seed + attempt - 1)["content"].strip()
            except OllamaError as e:
                rejected.append({"attempt": attempt, "errors": [f"Ollama: {e}"]})
                break
            errors = validate(
                answer,
                texts,
                llm.banned,
                max_chars=cfg.max_chars,
                min_sentences=min(cfg.min_sentences, len(facts)),
            )
            if not errors:
                text = answer
                break
            rejected.append({"attempt": attempt, "errors": errors[:20]})
            messages = [
                *messages,
                {"role": "assistant", "content": answer},
                {
                    "role": "user",
                    "content": "El resumen no cumple las reglas:\n- "
                    + "\n- ".join(errors[:10])
                    + "\nEscribilo de nuevo entero, corrigiendo eso.",
                },
            ]
    generator = "llm" if text is not None else "plantilla"
    if text is None:
        text = template_text(facts) if facts else "Sin datos nuevos para el resumen de hoy."
    return {
        "brief_date": day.isoformat(),
        "generated_at": now.astimezone(UTC).isoformat().replace("+00:00", "Z"),
        "generator": generator,
        "model": None if generator == "plantilla" else {"name": llm.model, "digest": digest},
        "prompt_version": PROMPT_VERSION,
        "prompt_sha256": PROMPT_SHA256,
        "attempts": attempts,
        "rejected": rejected,
        "text": text,
        "disclaimer": DISCLAIMER,
        "facts": [
            {
                "n": i,
                "kind": f.kind,
                "text": f.text,
                "source": f.source,
                "key": f.key,
                "as_of": f.as_of.astimezone(UTC).isoformat().replace("+00:00", "Z"),
                "panel": cfg.panels[f.kind],
            }
            for i, f in enumerate(facts, 1)
        ],
    }
