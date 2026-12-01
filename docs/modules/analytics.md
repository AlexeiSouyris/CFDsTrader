---
modulo: analytics
ruta: `engine/crates/analytics` (crate `cfds-analytics`)
lenguaje: Rust
estado: en curso (#1031)
resumen: Estudios descriptivos (estacionalidad, estudio de evento, correlación móvil) e Índice de Tensión de Chokepoints. No son pronósticos ni pruebas de hipótesis.
---

# analytics

## Responsabilidad (única)

- Calcular, con funciones puras, los estudios **descriptivos** del pasado que muestra la vista Estudios de la UI. Configuración en `config/analytics.toml` (una sección por estudio).
- No decide nada ni vota: no es una prueba de hipótesis, no usa el presupuesto de error y no va al registro de resultados.
- No lee la base: el gateway (`engine/crates/gateway/src/analytics.rs`) lee PostgreSQL, llama a este crate y sirve el resultado (contratos `gateway_*.v1` de `contracts/`).
- Estudio de evento (`event_study`): camino del precio en las N horas siguientes a la hora de publicación, por lado de la sorpresa, con banda de percentiles y `n`; solo datos anteriores al fuera de muestra (`oos_from`). La sorpresa de la EIA es el cambio contra su norma estacional (no hay consenso guardado); la del FOMC, alta o baja novedad contra un umbral fijo.
- Correlación móvil (`correlation`): Pearson de los cambios diarios entre pares de series en varias ventanas, solo con barras cerradas o publicadas, sin repintado, con marcas de quiebre de régimen (umbral en config).
- Índice de Tensión de Chokepoints (`tension`, #1119): puntaje 0–100 por paso con tres z-scores frente al pasado del mismo paso (tránsitos de PortWatch, cociente del AIS en vivo, conflicto de GDELT), con pesos, ventanas y bandas en `[chokepoint_tension]`. Solo filas disponibles hasta la hora calculada y línea base de días anteriores: sin repintado (test). Si falta un componente, su peso no cuenta.
- Estacionalidad (`seasonality`): año en curso de cada serie semanal de la EIA contra la banda mín/máx/promedio por semana ISO de los años anteriores; retornos mensuales con velas diarias cerradas (solo meses terminados).

## Estado

- Estacionalidad: `GET /api/v1/analytics/seasonality`, `gateway_seasonality.v1` (#1037).
- Estudio de evento: `GET /api/v1/analytics/event-study`, `gateway_event_study.v1` (#1038).
- Correlación móvil: `GET /api/v1/analytics/correlation`, `gateway_correlation.v1` (#1039).
- Índice de Tensión de Chokepoints: `GET /api/v1/chokepoints/tension`, `gateway_chokepoint_tension.v1` (#1119).
