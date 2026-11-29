"""Inventarios y producción semanales de energía de la EIA (ADR 0021, #877).

Escribe `eia_releases` (calendario del WPSR y del WNGSR) y `eia_weekly_values` (valores de las
series de `config/eia.toml`). Es contexto: se registra y se mide, no suma al puntaje (ADR 0003 §C).
No calcula nada sobre los valores (cambio semanal, promedio de 5 años, sorpresa): eso va en otro
Issue, en el lenguaje que corresponda.
"""
