---
modulo: energy
ruta: `intelligence/cfds_intel/energy`
lenguaje: Python
estado: en curso (#877)
resumen: Inventarios y producción semanales de energía de la EIA (ADR 0021) con su calendario de publicación, sin mirar el futuro.
---

# energy

## Responsabilidad (única)

- Ingesta de las 8 series semanales de la EIA de `config/eia.toml` (crudo, Cushing, SPR, gasolina, destilados, producción de crudo, uso de refinerías y almacenamiento de gas) por la API v2 oficial, con la clave `EIA_API_KEY` del `.env` del Mac mini. Guarda en `eia_weekly_values` (`eia_weekly_value.v1`), de solo agregar, con `first` y `revised` (ADR 0021 §3.3).
- Calendario de publicaciones del WPSR y del WNGSR en `eia_releases` (`eia_release.v1`): páginas de calendario (hora normal y feriados), cabecera del informe del WNGSR (publicaciones fuera de calendario) e índice de informes viejos del WPSR desde 2011 (`config/eia/wpsr_archive_index.txt`, leído una vez por un agente con el navegador). Hora del Este a UTC con `America/New_York`.
- Anti look-ahead: si la API trae una semana antes de su hora según el calendario, falla sin guardar. Sin hora documentada, `released_at` queda null y el valor no entra a ningún backtest.
- La clave nunca se imprime ni se guarda (`[REDACTED]` en todo error). Sin clave, falla con un error claro. Ante 403 o 429 se frena.
- **No** calcula nada sobre los valores (cambio semanal, promedio de 5 años, sorpresa): eso va en otro Issue. Es contexto: no suma al puntaje (ADR 0003 §C).

## Estado

- La terminal lo muestra por `GET /api/v1/energy` del gateway (`gateway_energy.v1`, #882).

- Ingesta, calendario e índice histórico (#877). Pendiente: que el dueño cree la clave para activar `history` y el cron de `live`.
