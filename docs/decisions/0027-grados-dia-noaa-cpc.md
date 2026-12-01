# 0027 – Grados-día de NOAA CPC (calefacción y refrigeración, ponderados por población)

- **Estado:** propuesta — pendiente de aprobación del dueño
- **Fecha:** 2026-12-01
- **Aprobada por:** (pendiente; el dueño, en modo de un solo constructor, `CLAUDE.md`). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #1126 (épica #1031, «Grados-día»). Código, apagado hasta la aprobación: #1128 (ingesta), #1130 (gateway), #1131 (panel).
- **Relacionados:** [ADR 0021](0021-eia-energia-semanal.md) (inventarios de destilados de la EIA, que se muestran al lado), [ADR 0003](0003-modelo-adaptativo-y-contexto.md) §C (el contexto se mide antes de sumar al puntaje).

## Contexto

El dueño eligió el 01-12-2026 «Grados-día» (épica #1031): los grados-día de calefacción (HDD) y de refrigeración (CDD) de EE. UU., **ponderados por población**, contra su **normal**, al lado de los inventarios semanales de destilados de la EIA. El frío explica buena parte de la demanda de gasóleo de calefacción y de gas natural.

Es una **fuente nueva** (`CLAUDE.md` §6): necesita este ADR aprobado antes de que la ingesta haga un solo pedido.

### Lo que se comprobó el 01-12-2026 (~17:50 UTC, `curl` con `User-Agent: cfds-intel/0.1 (automated data reader)`, cuatro pedidos)

| Punto | Dato |
|---|---|
| Página oficial | `https://www.cpc.ncep.noaa.gov/products/analysis_monitoring/cdus/degree_days/`. Dice que los productos semanales y mensuales ponderados de esa página **no se actualizan** (población del censo 2000, normales 1971-2000) y remite a los datos diarios |
| Datos diarios | `https://ftp.cpc.ncep.noaa.gov/htdocs/degree_days/weighted/daily_data/<año>/Population.Heating.txt` y `Population.Cooling.txt` (también `latest/`). `200 text/plain`, ~11 KB |
| Formato | Texto con `\|`. Tres líneas de cabecera (`Product: Daily Heating Degree Days`, `Regions: CPC::Regions::CensusDivisions`, `Weights: Population`), una línea `Region\|20260101\|20260102\|…` y una fila por región: las 9 divisiones del censo (`1`…`9`) y `CONUS`. Valores enteros |
| Normales | `…/daily_data/climatology/1981-2010/Population.Heating.txt` y `Population.Cooling.txt`: mismo formato, columnas `MMDD` (366, con `0229`) |
| Hora de publicación | **No está documentada.** El 01-12-2026 el archivo tenía `Last-Modified: Tue, 01 Dec 2026 08:07:26 GMT` y llegaba hasta el **29-11-2026**: un día aparece unas 32 h después de terminar. Se toma como dato observado, no como promesa |
| Revisiones | No documentadas. La página dice que los datos son **preliminares** («For final and verified monthly data, contact the National Climatic Data Center») |
| `robots.txt` | `ftp.cpc.ncep.noaa.gov/robots.txt` y `www.cpc.ncep.noaa.gov/robots.txt` responden 404 (no hay reglas) |
| Términos | NWS/NOAA: obra del gobierno de EE. UU., dominio público; la página enlaza el aviso `weather.gov/disclaimer`. **La revisión de términos es del dueño.** |

## Decisión (propuesta)

1. **Fuente:** solo los dos archivos diarios ponderados por población del año en curso (y, una vez, los años de `[load] start_year` en adelante) más los dos de normales 1981-2010. Nada de la página vieja semanal.
2. **Regiones:** se guardan `CONUS` y las 9 divisiones del censo, tal como vienen; el panel muestra `CONUS`.
3. **Hora (§5b, sin mirar el futuro):** cada valor vale desde **nuestra hora de lectura** (`available_at`), nunca desde la fecha del dato: la hora de publicación no está documentada. La base rechaza un `available_at` anterior al fin del día del dato. Para el histórico cargado de una vez, `available_at` = hora de esa carga (conservador: un backtest no lo ve antes).
4. **Revisiones:** tabla de **solo agregar**. Si un día cambia de valor en una lectura posterior, va una fila nueva con su propia `available_at`; nunca se pisa la anterior.
5. **Normal:** cada fila guarda la normal 1981-2010 de su `MMDD` (el 29 de febrero tiene la suya). La diferencia contra la normal y las sumas semanales las calcula el gateway (Rust), no la UI.
6. **Semanas:** el gateway suma de sábado a viernes, la misma semana que los inventarios de la EIA (que terminan el viernes). Una semana incompleta se marca como tal.
7. **Ritmo:** una lectura por día (cron, después de las 09:00 UTC). Dos archivos por lectura.
8. **Apagado hasta la aprobación:** `config/degree_days.toml`, `[source] enabled = false`. Apagado, el comando dice «apagado» y sale con 0 sin abrir ninguna conexión.
9. **Solo contexto:** no entra en señales ni estrategias sin el proceso de hipótesis (ADR 0003 §C).

### Qué tiene que decidir el dueño

- **Aprobar NOAA CPC** como fuente (y cambiar `enabled = true`), o no.
- Si aprueba: confirmar las normales **1981-2010** (las únicas publicadas en esa carpeta) y el año de inicio del histórico (`start_year`, propuesto 2015).

## Alternativas consideradas

- **Productos semanales de la página vieja** (`wsahddy.txt`): descartado, la propia NOAA dice que no se actualizan.
- **Calcular grados-día propios** con temperaturas por estación y población del censo: más trabajo, más supuestos, mismo resultado que el de la NOAA.
- **Proveedores pagos** (grados-día con pronóstico): preferencia del dueño, pagar solo si hace falta.

## Consecuencias

- Una tabla nueva de solo agregar (`degree_days`) y dos o cuatro pedidos por día cuando se encienda.
- El panel muestra «sin datos» hasta la primera lectura.
- Riesgos: datos preliminares que pueden cambiar; hora de publicación no documentada (por eso se usa la hora de lectura); normales de 1981-2010, que no reflejan el calentamiento más reciente (se dice en la UI).
