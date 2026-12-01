---
modulo: brief
ruta: `intelligence/cfds_intel/brief` y `intelligence/cfds_intel/llm`
lenguaje: Python
estado: en curso (#1122)
resumen: Brief diario 06:00 UTC: hechos de la base con su fuente y resumen en español del modelo local (Ollama), validado cita por cita.
---

# brief

## Responsabilidad (única)

- `python -m cfds_intel.brief --guardar` (cron, desde las 06:00 UTC, una vez por día): junta los hechos que se conocían a esa hora (`facts.py`): último movimiento de cada índice en velas cerradas de 15m (`candles`), calendario del día con previsión y anterior (`economic_events` + `calendar_estimates`), noticias de la Fed y el BCE (`news_items`), estado AIS de los pasos estrechos, picos de conflicto de GDELT por paso, EIA (último dato e informe del día), VIX y tasas del Tesoro. Cada hecho lleva tabla, fila, hora de disponibilidad y la vista de la UI donde se ve.
- Le pide al modelo local de `config/llm.toml` (Qwen3-8B en Ollama, solo localhost) un resumen de ≤ 1 página con `[n]` en cada oración, y lo valida (`validate.py`): cita al final de cada oración, cada número igual a uno de los hechos citados (sin cuentas ni redondeos), sin frases prohibidas (§5), sin markdown, tope de largo. Si falla, reintenta con los errores y otra semilla; si ninguno pasa, guarda la **plantilla** (los hechos tal cual con su cita). Nunca se guarda un texto sin validar.
- Guarda el documento `daily_brief.v1` en `daily_briefs` (migración 0072, solo agregar).
- `llm/`: configuración y cliente mínimo de Ollama, compartidos con el copiloto (#1124). Frases prohibidas en `[safety] banned`.
- **No** es una señal ni entra en estrategias: texto descriptivo, con aviso de que no es asesoramiento.
- Lo único que calcula es la variación nocturna en % entre dos cierres guardados (Decimal).

## Estado

- Hechos, generación, validación, guardado y cron (#1122). Ruta `GET /api/v1/brief` del gateway, vista «Brief diario» (cada `[n]` lleva a su dato y a la vista donde se ve) y mosaico en la Sala de Situación (#1123).
