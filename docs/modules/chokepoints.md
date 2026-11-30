---
modulo: chokepoints
ruta: `intelligence/cfds_intel/chokepoints`
lenguaje: Python
estado: en curso (#996)
resumen: Buques tanque por día (IMF PortWatch) y eventos de conflicto cerca (GDELT) en los pasos estrechos de energía (ADR 0022), sin mirar el futuro.
---

# chokepoints

## Responsabilidad (única)

- Ingesta de `Daily_Chokepoints_Data` de IMF PortWatch para los pasos de `config/chokepoints.toml` (Ormuz, Bab el-Mandeb, Suez, Malaca, Panamá, Bósforo, Buena Esperanza y Dover). Guarda por paso y día `n_tanker`, `n_total` y `capacity_tanker` en `chokepoint_transit_days` (`chokepoint_transit_day.v1`), de solo agregar.
- Anti look-ahead: `available_at` = hora en que nuestra descarga vio esa versión por primera vez, nunca la fecha del dato. Una revisión de PortWatch es una fila nueva; la vieja no se toca.
- Si PortWatch responde un error o una fila rara (paso o nombre que no coincide, cifra negativa o faltante), no guarda nada y sale con 1.
- Conteo de eventos de conflicto de GDELT por paso (`python -m cfds_intel.chokepoints conflict`): eventos de `gdelt_events` con `quad_class` de la config y `available_at` en los últimos `window_days`, cuyo país del hecho está entre los ribereños del paso. Guarda en `chokepoint_conflict_counts` (`chokepoint_conflict_count.v1`). "Cerca" es por país, no por radio: `gdelt_events` no tiene coordenadas.
- Fase 2 (#1000, #1016): `python -m cfds_intel.chokepoints ais --serve`, servicio launchd `com.cfdstrader.ais` (`infra/scripts/install_ais_service.sh`), WebSocket a AISStream.io desde el servidor. Se queda con buques tanque (tipo AIS 80 a 89, de `ShipStaticData`) dentro de `radius_km` de cada paso, como mucho una posición por buque cada `sample_minutes`, y guarda cada `flush_secs` en `vessel_positions` (`vessel_position.v1`, migración 0063, solo agregar). Retención `retention_days` (único borrado permitido, con llave) y tope `max_table_mb` (pasado el tope deja de guardar y avisa). Se reconecta solo con espera creciente. Sin `AISSTREAM_API_KEY` no se conecta. `ais --seconds N` es una prueba que no guarda.
- **No** calcula promedios ni cambios. Es contexto: no suma al puntaje. Cita: "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates".

## Estado

- Ingesta y cron diario (#996); conteo de conflicto de GDELT, cada hora (#997). Siguen: ruta del gateway (#998) y el globo con datos reales (#999).
