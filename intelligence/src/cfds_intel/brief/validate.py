"""Validación del texto del brief (#1122). Un texto que no pasa no se guarda.

Reglas:
- cada oración termina con una o más citas `[n]` justo antes del punto final, y cada `n` existe;
- cada número de una oración aparece en alguno de los hechos que esa oración cita (se comparan
  como decimales, sin signo: `0,47` = `+0.47`; `5` = `05`). Así el modelo no puede inventar,
  redondear ni hacer cuentas;
- ninguna frase prohibida (§5: órdenes, certezas, consejos);
- sin markdown (títulos, viñetas), con un mínimo de oraciones y un tope de largo.
"""

import re
from collections.abc import Sequence
from decimal import Decimal, InvalidOperation

from cfds_intel.llm.config import banned_hits

CITE = re.compile(r"\[(\d{1,3})\]")
END = re.compile(r"(?:\[\d{1,3}\]\s*)+[.!?](?=\s|$)")
# Fin de oración sin cita adentro de un pedazo: ". Mayúscula".
BARE_END = re.compile(r"[.!?]\s+[¿¡\"«(]?[A-ZÁÉÍÓÚÑ]")
NUMBER = re.compile(r"(?<![\w.,])\d+(?:[.,]\d+)?")
MARKDOWN = re.compile(r"^\s*(#|[-*•]\s|\d+[.)]\s)", re.MULTILINE)


def numbers(text: str) -> set[Decimal]:
    out = set()
    for tok in NUMBER.findall(CITE.sub(" ", text)):
        try:
            out.add(Decimal(tok.replace(",", ".")))
        except InvalidOperation:
            continue
    return out


def sentences(text: str) -> tuple[list[str], str]:
    """Las oraciones terminadas en cita y lo que sobra al final (sin cita)."""
    out, pos = [], 0
    for m in END.finditer(text):
        out.append(text[pos : m.end()].strip())
        pos = m.end()
    return out, text[pos:].strip()


def validate(
    text: str,
    facts: Sequence[str],
    banned: tuple[re.Pattern[str], ...],
    *,
    max_chars: int,
    min_sentences: int,
) -> list[str]:
    """Los errores del texto (vacío = válido). `facts[i]` es el hecho `[i + 1]`."""
    errors: list[str] = []
    if not text.strip():
        return ["texto vacío"]
    if len(text) > max_chars:
        errors.append(f"largo {len(text)} > {max_chars} caracteres")
    if MARKDOWN.search(text):
        errors.append("tiene títulos o viñetas: tiene que ser texto corrido")
    for hit in banned_hits(text, banned):
        errors.append(f"frase prohibida: «{hit}»")
    found, rest = sentences(text)
    if rest:
        errors.append(f"oración sin cita al final: «{rest[:80]}»")
    if len(found) < min_sentences:
        errors.append(f"{len(found)} oraciones con cita; mínimo {min_sentences}")
    fact_numbers = [numbers(f) for f in facts]
    for s in found:
        body = END.sub("", s)
        if BARE_END.search(body):
            errors.append(f"oración sin cita: «{s[:80]}»")
        cited = [int(n) for n in CITE.findall(s)]
        bad = [n for n in cited if not 1 <= n <= len(facts)]
        if bad:
            errors.append(f"cita a un hecho que no existe {bad}: «{s[:80]}»")
            continue
        allowed: set[Decimal] = set().union(*(fact_numbers[n - 1] for n in cited))
        extra = sorted(numbers(s) - allowed)
        if extra:
            errors.append(
                f"números que no están en los hechos citados {[str(x) for x in extra]}: «{s[:80]}»"
            )
    return errors
