---
modulo: tankers
ruta: `intelligence/cfds_intel/tankers`
lenguaje: Python
estado: en curso (#1048)
resumen: Buques tanque del AIS: carga estimada por calado, posible almacenamiento flotante y cruce con la lista SDN de OFAC (apagado hasta el ADR 0024).
---

# tankers

## Responsabilidad (única)

- `python -m cfds_intel.tankers snapshot` (cron cada hora): lee `ais_vessel_statics` y `ais_positions` (módulo `chokepoints`, ADR 0022) y guarda una fila por buque tanque visto en las últimas `max_report_age_hours` en `tanker_estimates` (`tanker_estimate.v1`, migración 0065, solo agregar, retención con llave).
- Carga estimada (`cargo.py`): clase por eslora y manga, porte bruto por coeficiente de bloque, fracción de carga por calado entre lastre y cargado. Con historia propia de calado de al menos `history_min_days`, usa los calados mínimo y máximo del buque. «Desconocido» con su motivo cuando no hay medidas o calado, el calado no encaja o el buque está amarrado. **No es una medición.**
- Posible almacenamiento flotante (`storage.py`): cargado y quieto (`sog ≤ max_knots`, no amarrado) al menos `min_days` seguidos, sin huecos de más de `max_gap_hours`. Solo en las zonas que escucha el AIS.
- Sanciones (`sanctions.py`): lista SDN de OFAC, solo filas de buques, cruce por IMO y por MMSI sin IMO que lo contradiga. `python -m cfds_intel.tankers sanctions` guarda en `sanctioned_vessels` (`sanctioned_vessel.v1`). **Apagado** (`[sanctions] enabled = false`) hasta que el dueño apruebe el ADR 0024.
- Todo en `config/tankers.toml`. Funciones puras; solo datos con hora ≤ la del cálculo.
- **No** es señal ni entra en estrategias: contexto descriptivo con incertidumbre.

## Origen

Adaptado de Tanker Tracker (github.com/lmillan1216/tanker-tracker, MIT). Atribución en `THIRD_PARTY_NOTICES.md`.

## Estado

- Ingesta y foto horaria (#1048). Ruta `GET /api/v1/tankers` y panel «Buques tanque: carga estimada» en la vista Energía (#1049). Sigue: marcar los buques en el globo cuando termine su rediseño (#1035).
