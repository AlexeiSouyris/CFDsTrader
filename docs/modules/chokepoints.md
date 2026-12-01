---
modulo: chokepoints
ruta: `intelligence/cfds_intel/chokepoints`
lenguaje: Python
estado: en curso (#996)
resumen: Tránsitos diarios (PortWatch), conflicto (GDELT) y buques AIS en vivo de fuente intercambiable con el estado de cada paso (ADR 0022, 0025).
---

# chokepoints

## Responsabilidad (única)

- Ingesta de `Daily_Chokepoints_Data` de IMF PortWatch para los pasos de `config/chokepoints.toml` (Ormuz, Bab el-Mandeb, Suez, Malaca, Panamá, Bósforo, Buena Esperanza y Dover). Guarda por paso y día `n_tanker`, `n_total` y `capacity_tanker` en `chokepoint_transit_days` (`chokepoint_transit_day.v1`), de solo agregar.
- Anti look-ahead: `available_at` = hora en que nuestra descarga vio esa versión por primera vez, nunca la fecha del dato. Una revisión de PortWatch es una fila nueva; la vieja no se toca.
- Si PortWatch responde un error o una fila rara (paso o nombre que no coincide, cifra negativa o faltante), no guarda nada y sale con 1.
- Conteo de eventos de conflicto de GDELT por paso (`python -m cfds_intel.chokepoints conflict`): eventos de `gdelt_events` con `quad_class` de la config y `available_at` en los últimos `window_days`, cuyo país del hecho está entre los ribereños del paso. Guarda en `chokepoint_conflict_counts` (`chokepoint_conflict_count.v1`). "Cerca" es por país, no por radio: `gdelt_events` no tiene coordenadas.
- Fase 2 (#1000, #1016): `python -m cfds_intel.chokepoints ais --serve`, servicio launchd `com.cfdstrader.ais` (`infra/scripts/install_ais_service.sh`), WebSocket a AISStream.io desde el servidor. Se queda con buques tanque (tipo AIS 80 a 89, de `ShipStaticData`) dentro de `radius_km` de cada paso, como mucho una posición por buque cada `sample_minutes`, y guarda cada `flush_secs` en `vessel_positions` (`vessel_position.v1`, migración 0063, solo agregar). Retención `retention_days` (único borrado permitido, con llave) y tope `max_table_mb` (pasado el tope deja de guardar y avisa). Se reconecta solo con espera creciente. Sin `AISSTREAM_API_KEY` no se conecta. `ais --seconds N` es una prueba que no guarda.
- #1032: el servicio guarda también cargueros (tipos `ship_type_min` a `ship_type_max`, hoy 70 a 89) y las rutas clave `[[ais.lane]]`, en `ais_positions` (`ais_position.v1`, migración 0064; `vessel_positions` queda congelada). Datos estáticos con categoría estimada (`classify.py`: tipo AIS, después eslora/manga y el nombre solo para desempatar, con confianza) en `ais_vessel_statics`. Submuestreo pasados `downsample_after_days`. Cada `[ais.status] every_minutes` calcula el estado de cada paso (`status.py`: buques en movimiento en la ventana frente a la mediana de los días anteriores con la fuente andando) en `chokepoint_ais_status`, también con la fuente caída («sin datos», con desde cuándo).
- ADR 0025 (#1105): la fuente en vivo es intercambiable con `[ais] source` = `aisstream` | `datalastic` | `myshiptracking` | `none` (AISStream se apaga el 31-12-2026). Datalastic (`vessel_inradius`, un círculo por paso) y MyShipTracking (`vessel/zone`, una caja por paso y, si se pide, por ruta) se consultan por REST cada `poll_minutes` (`rest.py`), con tope de créditos por día anotado en `credits_file`; sin su clave (`DATALASTIC_API_KEY`, `MYSHIPTRACKING_API_KEY`) quedan apagadas. Pasan por el mismo `Tracker` (zonas, submuestreo, clasificación). Cada fila guarda su `source` (migración 0068) y el estado de los pasos usa solo las posiciones de la fuente elegida: con una fuente nueva la línea base se rehace sola. `ais --serve --source X` (doble corrida) guarda sin calcular el estado.
- ADR 0025 §1 (#1106): `python -m cfds_intel.chokepoints gfw` (cron diario) pide a Global Fishing Watch (4Wings report, `public-global-presence:latest`) la presencia diaria por celda de 0,1° en la caja de cada paso (y de las rutas si `[gfw] include_lanes`), filtrada por `vessel_types`, de los últimos `days_back` días. Guarda en `chokepoint_presence_days` (`chokepoint_presence_day.v1`, migración 0069): una versión nueva de un día solo si sus celdas cambiaron, con `available_at` = fin de la descarga (atraso de 72 a 96 h). Retención `retention_days`. Sin `GFW_API_KEY`: «GFW sin clave: apagado». CC BY-NC 4.0, «Powered by Global Fishing Watch».
- **No** calcula promedios ni cambios de PortWatch. Es contexto: no suma al puntaje. Cita: "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates".

## Estado

- Ingesta y cron diario (#996); conteo de conflicto de GDELT, cada hora (#997). Siguen: ruta del gateway (#998) y el globo con datos reales (#999).
