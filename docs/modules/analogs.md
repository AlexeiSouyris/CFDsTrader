---
modulo: analogs
ruta: `intelligence/cfds_intel/analogs`
lenguaje: Python
estado: hecho
resumen: Búsqueda de situaciones históricas similares (análogos v1 sobre velas diarias).
---

# analogs

## Responsabilidad (única)

- Búsqueda de situaciones históricas similares en otras empresas e índices. Hoy (v1, #148, spec §13): forma de las últimas 20 velas diarias de los índices (z-score + DTW), 20 vecinos sin look-ahead ni episodios repetidos, retornos a 1/5/20 sesiones, +2R antes que −1R y contexto de volatilidad y tasas
- lee `daily_indicators` y el tercio de la volatilidad (`daily_vol_terciles`) de Rust y no recalcula indicadores. `config/analogs.toml`, `python -m cfds_intel.analogs`
- con `--guardar`, cada informe va a `analog_reports` como `analog_report.v1` (solo agregar, #294) para que el gateway y la UI lo lean
- ¿Y si…? (#1041, `analogs/whatif`, `config/whatif.toml`, `python -m cfds_intel.analogs.whatif [--guardar]`): episodios históricos de un shock (crudo ±X %, 10Y ±Y pb, salto del VIX, gap del S&P 500 futuro), separados por `min_gap_sessions`, y la reacción acumulada de US100, US500, DE40, crudo y oro desde el último cierre antes del shock hasta `h` sesiones después de conocido, en percentiles (rango más cercano, `search.nearest_rank`) con su n y «datos insuficientes» debajo de `min_episodes`. Solo valores ya publicados (la primera publicación de cada fecha) y solo antes del fuera de muestra de cada serie (`models.splits.plan`). Con `--guardar` va a `whatif_reports` (migración 0066, solo agregar) como `whatif_report.v1`; el efecto en las posiciones paper lo calcula Rust (riesgo)

## Estado

- v1 sobre diarias (#148)
- informes guardados (#294)
- ¿Y si…?: episodios de shocks (#1041)
