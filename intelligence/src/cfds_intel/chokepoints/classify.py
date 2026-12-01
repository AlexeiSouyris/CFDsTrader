"""Categoría de un buque desde sus datos estáticos de AIS (#1032), con su confianza.

Función pura, umbrales de `[ais.classify]` en config/chokepoints.toml. Orden de las pruebas:
1. el tipo AIS (70 a 79 carga, 80 a 89 buque tanque; el resto «otro»), que es lo declarado;
2. las medidas declaradas (eslora = A + B, manga = C + D), que separan crudo de producto y
   contenedores de granel con confianza baja (hay solapes);
3. el nombre, solo para desempatar cuando las medidas no deciden (o para gaseros, que el tipo no
   separa de los petroleros), con confianza media o baja.
Nunca devuelve más certeza que la que dan los datos: `basis` dice de dónde salió.
"""

import re
from dataclasses import dataclass

from cfds_intel.chokepoints.config import ClassifyConfig

CATEGORIES = (
    "tanker_crude",
    "tanker_product",
    "tanker",
    "gas_lng",
    "gas_lpg",
    "container_ulcv",
    "container",
    "bulk",
    "general_cargo",
    "cargo",
    "other",
)


@dataclass(frozen=True)
class Category:
    category: str
    confidence: str  # alta | media | baja
    basis: str


def _has_word(name: str | None, words: tuple[str, ...]) -> str | None:
    if not name:
        return None
    text = " " + re.sub(r"[^A-Z0-9 ]+", " ", name.upper()) + " "
    for w in words:
        if f" {w} " in text:
            return w
    return None


def _m(x: float) -> str:
    return f"{x:.0f} m"


def classify(
    cfg: ClassifyConfig,
    ship_type: int,
    length_m: float | None,
    beam_m: float | None,
    name: str | None,
) -> Category:
    t = f"tipo AIS {ship_type}"
    if 80 <= ship_type <= 89:
        if w := _has_word(name, cfg.lng_words):
            return Category("gas_lng", "media", f"{t} (buque tanque) + nombre con «{w}»")
        if w := _has_word(name, cfg.lpg_words):
            return Category("gas_lpg", "baja", f"{t} (buque tanque) + nombre con «{w}»")
        if length_m is not None and length_m >= cfg.crude_min_length_m:
            return Category(
                "tanker_crude",
                "baja",
                f"{t} + eslora {_m(length_m)} (≥ {_m(cfg.crude_min_length_m)})",
            )
        if length_m is not None and length_m < cfg.product_max_length_m:
            return Category(
                "tanker_product",
                "baja",
                f"{t} + eslora {_m(length_m)} (< {_m(cfg.product_max_length_m)})",
            )
        return Category("tanker", "alta", f"{t}: buque tanque, sin separar crudo de producto")
    if 70 <= ship_type <= 79:
        return _cargo(cfg, t, length_m, beam_m, name)
    return Category("other", "alta", f"{t}: ni carga ni buque tanque")


def _cargo(
    cfg: ClassifyConfig, t: str, length_m: float | None, beam_m: float | None, name: str | None
) -> Category:
    if length_m is not None and length_m >= cfg.ulcv_min_length_m:
        return Category(
            "container_ulcv",
            "media",
            f"{t} + eslora {_m(length_m)} (≥ {_m(cfg.ulcv_min_length_m)})",
        )
    ratio = length_m / beam_m if length_m and beam_m else None
    if ratio is not None and length_m is not None:
        dims = f"eslora {_m(length_m)}, eslora/manga {ratio:.1f}"
        if ratio >= cfg.container_min_lb_ratio and length_m >= cfg.container_min_length_m:
            return Category("container", "baja", f"{t} + {dims}")
        if ratio <= cfg.bulk_max_lb_ratio and length_m >= cfg.bulk_min_length_m:
            return Category("bulk", "baja", f"{t} + {dims}")
    cw, bw = _has_word(name, cfg.container_words), _has_word(name, cfg.bulk_words)
    if cw and not bw:  # si el nombre apunta a los dos, no desempata
        return Category("container", "baja", f"{t} + nombre con «{cw}» (desempate)")
    if bw and not cw:
        return Category("bulk", "baja", f"{t} + nombre con «{bw}» (desempate)")
    if length_m is not None and length_m < cfg.general_cargo_max_length_m:
        return Category(
            "general_cargo",
            "baja",
            f"{t} + eslora {_m(length_m)} (< {_m(cfg.general_cargo_max_length_m)})",
        )
    return Category("cargo", "alta", f"{t}: carga, sin datos para separar el tipo")
