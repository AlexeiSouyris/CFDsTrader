---
modulo: analytics
ruta: `engine/crates/analytics` (crate `cfds-analytics`)
lenguaje: Rust
estado: en curso (#1031)
resumen: Estudios descriptivos, Índice de Tensión de Chokepoints y huecos de AIS (flota oscura). No son pronósticos ni pruebas de hipótesis.
---

# analytics

## Responsabilidad (única)

- Calcular, con funciones puras, los estudios **descriptivos** del pasado que muestra la vista Estudios de la UI. Configuración en `config/analytics.toml` (una sección por estudio).
- No decide nada ni vota: no es una prueba de hipótesis, no usa el presupuesto de error y no va al registro de resultados.
- No lee la base: el gateway (`engine/crates/gateway/src/analytics.rs`) lee PostgreSQL, llama a este crate y sirve el resultado (contratos `gateway_*.v1` de `contracts/`).
- Estudio de evento (`event_study`): camino del precio en las N horas siguientes a la hora de publicación, por lado de la sorpresa, con banda de percentiles y `n`; solo datos anteriores al fuera de muestra (`oos_from`). La sorpresa de la EIA es el cambio contra su norma estacional (no hay consenso guardado); la del FOMC, alta o baja novedad contra un umbral fijo.
- Correlación móvil (`correlation`): Pearson de los cambios diarios entre pares de series en varias ventanas, solo con barras cerradas o publicadas, sin repintado, con marcas de quiebre de régimen (umbral en config).
- Índice de Tensión de Chokepoints (`tension`, #1119): puntaje 0–100 por paso con tres z-scores frente al pasado del mismo paso (tránsitos de PortWatch, cociente del AIS en vivo, conflicto de GDELT), con pesos, ventanas y bandas en `[chokepoint_tension]`. Solo filas disponibles hasta la hora calculada y línea base de días anteriores: sin repintado (test). Si falta un componente, su peso no cuenta.
- Flota oscura (`dark_fleet`, #1120): huecos de AIS de buques tanque en cajas de transbordo (STS) de `[dark_fleet]`: última posición dentro de la caja, la siguiente `min_gap_hours` o más después y la fuente viendo la caja en al menos `min_coverage` de esas horas. Hueco de AIS ≠ apagado intencional. El almacenamiento flotante no se recalcula (sale de `tanker_estimates`, #1058).
- Alertas compuestas (`composite_alerts`, #1121): reglas de `config/composite_alerts.toml` (Y de condiciones sobre ITC, estado AIS de un paso, movimiento del día en ATR —con el ATR de Wilder de `cfds-indicators`—, nivel del VIX y sorpresa del calendario), evaluación pura y enfriamiento por regla. **Solo avisos, nunca órdenes** (test `composite_alerts_never_reach_orders`).
- Estacionalidad (`seasonality`): año en curso de cada serie semanal de la EIA contra la banda mín/máx/promedio por semana ISO de los años anteriores; retornos mensuales con velas diarias cerradas (solo meses terminados).

## Estado

- Estacionalidad: `GET /api/v1/analytics/seasonality`, `gateway_seasonality.v1` (#1037).
- Estudio de evento: `GET /api/v1/analytics/event-study`, `gateway_event_study.v1` (#1038).
- Correlación móvil: `GET /api/v1/analytics/correlation`, `gateway_correlation.v1` (#1039).
- Índice de Tensión de Chokepoints: `GET /api/v1/chokepoints/tension`, `gateway_chokepoint_tension.v1` (#1119).
- Flota oscura: `GET /api/v1/ais/dark-fleet`, `gateway_dark_fleet.v1` (#1120).
- Alertas compuestas: `GET /api/v1/alerts/composite`, `gateway_composite_alerts.v1`; avisos en `composite_alert_events` (`composite_alert_event.v1`) (#1121).
