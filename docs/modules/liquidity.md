---
modulo: liquidity
ruta: `engine/crates/liquidity`
lenguaje: Rust
estado: hecho
resumen: Marco ICT (sweep, FVG, BOS/CHoCH, order blocks) y mapa de liquidez informativo de la spec §5.4.1.
---

# liquidity

## Responsabilidad (única)

- Marco ICT (spec §5.4): sweep de pivotes de 1h, FVG, rupturas de estructura (BOS/CHoCH) y order blocks
- mapa de liquidez informativo de la spec §5.4.1 (`levels`: EQH/EQL con los pivotes de `patterns`, PDH/PDL y PWH/PWL con el calendario de `market-data`, máximo y mínimo de las ventanas UTC de sesión, números redondos más cercanos por encima y por debajo del cierre con pasos por instrumento en `[round_numbers]` (`round_number_levels`, `round_high`/`round_low`, #497), y su estado intacto/barrido/roto o vencido, contrato `liquidity_level.v1`)
- volumen relativo de la vela de un sweep contra la mediana de las velas anteriores (`sweeps_with_volume_at`, #497; vacío si no hay volumen)
- estadísticas informativas de §5.4.1 (`stats`: eventos de FVG en 15m, 1h y 1d con toque, mitad, llenado, vencimiento y reacción, `fvg_event.v1`; gaps de apertura diarios, `opening_gap.v1`; agregados por instrumento, timeframe, dirección y tercil de tamaño con IC de Wilson, `liquidity_stats.v1`)
- desequilibrio aproximado desde el precio (`imbalance`: velas de desplazamiento e índice de −1 a +1, `imbalance.v1`; no es flujo de órdenes)
- rechazo de la spec §9.1 (`rejection_state_at`: martillo o estrella fugaz que toca un nivel, un FVG o un order block, o un sweep que cierra adentro, reuniendo los detectores existentes)
- perfil de volumen desde barras con volumen (`profile`: POC y área de valor, casillero por tick; movido de `research::program4_c` en #967, que lo reexporta)
- niveles de sesión y flujo **estimado** desde velas (`session_flow`, #967, lecciones 11.5 a 11.7 de la Academia, solo informativo): rango de apertura, initial balance, overnight, día anterior y área de valor del día anterior con la sesión de `config/sessions.toml`; delta estimado por vela (no es delta real), acumulado de la sesión, toques de niveles, agotamiento y divergencia con pivotes confirmados; config en `config/session_flow.toml`, contrato `academy_session_flow.v1`
- absorción **aproximada** desde velas (`absorption`, #916, lección 11.4 de la Academia, solo informativa y educativa): vela cerrada con volumen relativo ≥ X (mediana de N velas, la misma función que la barrida), rango ≤ Y × ATR y un toque a un nivel que ya existía (los que pasa el que llama: mapa de liquidez y niveles de sesión; más los soportes y resistencias de pivotes confirmados de `patterns`), con el giro de las K velas siguientes como contexto; sin volumen (IG), nada; umbrales **provisorios** en `[absorption]`, contrato `absorption.v1`
- config en `config/liquidity.toml`

## Estado

- hecho (#43)
- mapa de liquidez (#231)
- estadísticas de FVG y gaps y desequilibrio (#231, guardadas con el ejemplo `liquidity_stats` de `cfds-ingest`)
- rechazo (#220)
- números redondos y volumen de la barrida (#497, informativos)
- niveles redondos guardados con el ejemplo `liquidity_levels` (#504, migración 0045)
- niveles de sesión y flujo estimado (#967, informativos, para la Academia)
- absorción aproximada (#916, educativa, umbrales provisorios a aprobar por el dueño)
