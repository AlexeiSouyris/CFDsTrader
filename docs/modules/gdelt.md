---
modulo: gdelt
ruta: `intelligence/cfds_intel/gdelt`
lenguaje: Python
estado: en curso (#876)
resumen: Ingesta de GDELT 2.0 (ADR 0020): notas del GKG de finanzas y energía y eventos de geopolítica, sin mirar el futuro.
---

# gdelt

## Responsabilidad (única)

- **Ingesta de GDELT 2.0** (ADR 0020, #876) desde los archivos crudos de `data.gdeltproject.org/gdeltv2/`: `lastupdate.txt`, el final de `masterfilelist.txt` (pedido parcial con `Range`) y los `*.export.CSV.zip` y `*.gkg.csv.zip` de cada lote de 15 minutos. Solo el flujo en inglés. Nunca la API DOC, ni BigQuery, ni el texto de las notas.
- **Qué guarda:** notas del GKG con algún tema de `config/gdelt.toml` en `gdelt_articles` (`gdelt_article.v1`: dominio, enlace, título tal como viene, temas, países FIPS y tono de GDELT), eventos raíz con código CAMEO raíz 13 o 15–20 en `gdelt_events` (`gdelt_event.v1`: códigos, nunca nombres de actores) y cada intento por archivo en `gdelt_batches` (`gdelt_batch.v1`: registro de huecos y de las horas reales). Las tres tablas son de solo agregar.
- **Qué no guarda nunca:** nombres de personas (`Actor1Name`, `Actor2Name`, `V1PERSONS`, `V2ENHANCEDPERSONS`, `V2.1ALLNAMES`), citas, autores, coordenadas, imágenes ni el `.zip` (se lee en memoria).
- **Horas:** `batch_at` = hora del lote (= `DATEADDED` = prefijo de `GKGRECORDID`; si no coinciden, el lote falla). `available_at` = la más tardía entre `batch_at` y el `Last-Modified` del archivo. `retrieved_at` = cuándo se bajó. En el backtest se suma `[backtest] slack_minutes`.
- **Descarga respetuosa:** un pedido por vez, ≥ 1 s entre pedidos, User-Agent genérico, MD5 y tamaño verificados, hasta 3 reintentos ante 5xx o red. Ante 403, 429 o una página HTML se frena, registra `blocked` y avisa en `ops_events` (target `gdelt`). Un lote que falta queda como hueco: se reintenta en los ciclos siguientes (hasta `[cycle] max_backlog_per_cycle` por ciclo) y nunca se rellena.
- **Comandos** (solo con `CFDS_DATA_MACHINE=1`): `python -m cfds_intel.gdelt` (un ciclo; cron a los :06, :21, :36 y :51) y `python -m cfds_intel.gdelt --backfill [días]` (carga histórica, 7 días por omisión).
- **Cita:** toda vista que muestre estos datos dice "Fuente: The GDELT Project" con enlace a https://www.gdeltproject.org/. Es contexto: no suma al puntaje (ADR 0003 §C).

## Estado

- Ingesta, tablas (migración 0056) y contratos en #876. Falta medir un día y fijar `[events] min_num_articles`.
