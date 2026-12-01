---
modulo: analytics
ruta: `engine/crates/analytics` (crate `cfds-analytics`)
lenguaje: Rust
estado: en curso (#1031)
resumen: Estudios descriptivos de la vista Estudios (estacionalidad, estudio de evento, correlación móvil). No son pronósticos ni pruebas de hipótesis.
---

# analytics

## Responsabilidad (única)

- Calcular, con funciones puras, los estudios **descriptivos** del pasado que muestra la vista Estudios de la UI. Configuración en `config/analytics.toml` (una sección por estudio).
- No decide nada ni vota: no es una prueba de hipótesis, no usa el presupuesto de error y no va al registro de resultados.
- No lee la base: el gateway (`engine/crates/gateway/src/analytics.rs`) lee PostgreSQL, llama a este crate y sirve el resultado (contratos `gateway_*.v1` de `contracts/`).
- Estacionalidad (`seasonality`): año en curso de cada serie semanal de la EIA contra la banda mín/máx/promedio por semana ISO de los años anteriores; retornos mensuales con velas diarias cerradas (solo meses terminados).

## Estado

- Estacionalidad: `GET /api/v1/analytics/seasonality`, `gateway_seasonality.v1` (#1037).
