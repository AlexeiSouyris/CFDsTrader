---
modulo: degree_days
ruta: `intelligence/cfds_intel/degree_days`
lenguaje: Python
estado: en curso (#1128), apagado hasta aprobar el ADR 0027
resumen: Grados-día diarios de calefacción y refrigeración de EE. UU., ponderados por población, de NOAA CPC, con la normal 1981-2010 de cada día.
---

# degree_days

## Responsabilidad (única)

- `python -m cfds_intel.degree_days [--backfill]` (cron, una vez por día): lee los archivos diarios `Population.Heating.txt` y `Population.Cooling.txt` del año (y de las normales) de NOAA CPC y guarda en `degree_days` (`degree_day.v1`, migración 0070, solo agregar) los días nuevos o cambiados de los últimos `days_back` días.
- §5b: `available_at` = hora de nuestra lectura (NOAA no documenta la de publicación). Un día que no terminó en todo EE. UU. contiguo (08:00 UTC del día siguiente) es un error.
- Un archivo raro (cabecera, región, fecha o valor) frena la corrida entera: no se guarda nada a medias.
- **No** calcula sumas semanales ni la diferencia contra la normal: eso es del gateway (Rust). No es una señal.
- Todo en `config/degree_days.toml`. **Apagado** (`[source] enabled = false`) hasta que el dueño apruebe el ADR 0027: no abre ninguna conexión.

## Estado

- Ingesta, contrato y migración (#1128). Ruta `GET /api/v1/degree-days` (`gateway_degree_days.v1`, sumas semanales sábado-viernes contra la normal, en Rust) (#1130). Panel de Energía (#1131) aparte.
