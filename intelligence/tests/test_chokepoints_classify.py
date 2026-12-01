"""Categoría de buques desde AIS (#1032): tipo, medidas y nombre solo para desempatar."""

from pathlib import Path

import pytest

from cfds_intel.chokepoints.classify import CATEGORIES, classify
from cfds_intel.chokepoints.config import load_config

ROOT = Path(__file__).resolve().parents[2]
C = load_config((ROOT / "config" / "chokepoints.toml").read_text()).ais.classify


@pytest.mark.parametrize(
    ("ship_type", "length", "beam", "name", "category", "confidence"),
    [
        (80, 333.0, 60.0, "SOME VLCC", "tanker_crude", "baja"),
        (84, 183.0, 32.0, None, "tanker_product", "baja"),
        (81, 215.0, 32.0, None, "tanker", "alta"),
        (80, None, None, None, "tanker", "alta"),
        (84, 295.0, 46.0, "ARCTIC LNG CARRIER", "gas_lng", "media"),
        (82, 225.0, 36.0, "BW GAS VOYAGER", "gas_lpg", "baja"),
        (70, 399.0, 61.0, None, "container_ulcv", "media"),
        (70, 300.0, 40.0, None, "container", "baja"),
        (70, 292.0, 45.0, None, "bulk", "baja"),
        (70, 120.0, 20.0, None, "general_cargo", "baja"),
        (79, None, None, "MAERSK EXAMPLE", "container", "baja"),
        (79, None, None, "STAR BULKER", "bulk", "baja"),
        (79, None, None, "STAR BULK ONE", "cargo", "alta"),
        (79, None, None, None, "cargo", "alta"),
        (60, 300.0, 40.0, "MSC CRUISE", "other", "alta"),
    ],
)
def test_categorias(
    ship_type: int,
    length: float | None,
    beam: float | None,
    name: str | None,
    category: str,
    confidence: str,
) -> None:
    c = classify(C, ship_type, length, beam, name)
    assert (c.category, c.confidence) == (category, confidence)
    assert c.category in CATEGORIES and 0 < len(c.basis) <= 200


def test_el_nombre_no_le_gana_a_las_medidas() -> None:
    # Medidas de granelero con nombre de naviera de contenedores: manda la medida.
    assert classify(C, 70, 290.0, 45.0, "MSC BULKY").category == "bulk"


def test_palabra_entera_no_pedazo() -> None:
    # «ONE» no es «ONEGA»; «GAS» no es «GASPAR».
    assert classify(C, 79, None, None, "ONEGA").category == "cargo"
    assert classify(C, 80, None, None, "GASPAR").category == "tanker"
