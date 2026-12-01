# 0025 – Reemplazo de AISStream como fuente AIS

- **Estado:** aprobada en parte (GFW y pruebas pagas); el receptor propio + AISHub no se aprobó
- **Fecha:** 2026-12-01
- **Aprobada por:** el dueño (Alexei), 01-12-2026, tarjeta: «Apruebo GFW (gratis)» y «Apruebo pruebas pagas». No eligió «Apruebo receptor + AISHub». Modo de un solo constructor (`CLAUDE.md`). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #1078
- **Relacionados:** [ADR 0022](0022-buques-de-energia-ais.md) (PortWatch, GDELT y AIS en vivo con AISStream), módulo `chokepoints` (`docs/modules/chokepoints.md`).

## Contexto

La documentación de AISStream dice, leída el 01-12-2026: «aisstream.io will be deprecated and shut down on December 31, 2026 (UTC)». Agrega que la API dejará de estar disponible y **no recomienda ningún reemplazo** ([documentación](https://aisstream.io/documentation)).

Hoy AISStream alimenta la fase 2 del ADR 0022: el servicio `ais --serve` (launchd `com.cfdstrader.ais`) guarda cargueros y buques tanque (tipos AIS 70 a 89) dentro de 60 km de 8 pasos estrechos y de 7 rutas clave (`config/chokepoints.toml`, `[ais]`), una posición por buque cada 15 minutos, y calcula el estado de cada paso (`status.py`). Según la medición anotada en la config, son unos 1500 buques. Desde el 01-01-2027 esa fuente no existe.

El dueño eligió el 01-12-2026: «Investigá y proponé ADR». Preferencia del dueño: **fuentes gratis primero; pagar solo si hace falta.**

Lo que necesitamos de una fuente, en orden:

1. Cobertura de los pasos: Ormuz, Bab el-Mandeb, Suez, Malaca, Panamá y el Bósforo (más Buena Esperanza, Dover y las rutas).
2. Posiciones más datos estáticos y de viaje (tipo, medidas, destino, calado, ETA), porque `classify.py` y el contrato `ais_vessel_static.v1` los usan.
3. Latencia: en vivo o, como mínimo, con un atraso conocido de horas o pocos días.
4. Costo mensual bajo o cero.

## Lo que se comprobó el 01-12-2026

Lectura de páginas oficiales y, donde no había precio oficial, de perfiles de terceros (marcado así). **No se creó ninguna cuenta ni clave, no se aceptaron términos y no se descargó ningún archivo de datos.** Los términos se resumen en una línea tal como los dice cada fuente; la revisión legal es del dueño.

### Gratis

| Fuente | Cobertura | Latencia | Datos | API y límites | Precio | Términos (como los dicen) | Fuente leída |
|---|---|---|---|---|---|---|---|
| **AISHub** (intercambio comunitario) | Mundial, red comunitaria de estaciones en tierra. **No hay garantía de cobertura en los pasos**: depende de que alguien tenga un receptor cerca (hay que mirar su mapa de cobertura) | En vivo; a cada estación se le pide demora ≤ 10 s | Posición, rumbo, velocidad, estado; tipo, medidas A–D, IMO, nombre; `DEST`, `DRAUGHT`, `ETA` | REST `data.aishub.net/ws.php`, JSON/XML/CSV, filtro por caja `latmin/latmax/lonmin/lonmax`, **1 pedido por minuto** | 0 €, **a cambio de aportar un receptor propio**: ≥ 10 buques en cobertura (promedio de 7 días), ≥ 90 % de tiempo arriba, submuestreo ≤ 60 s | No se puede pasar el dato crudo a terceros; citar «Data: AISHub contributors»; no apto para navegar | [join-us](https://www.aishub.net/join-us), [API](https://www.aishub.net/api), [términos](https://www.aishub.net/terms) |
| **Receptor propio** (dAISy o RTL-SDR + [AIS-catcher](https://github.com/jvde-github/AIS-catcher)) | Solo lo que se ve desde la antena: decenas de km de costa. **No ve ningún paso estrecho por sí solo**; sirve como «entrada» a AISHub | En vivo | Todo lo que emite el buque | NMEA por USB/UDP/TCP; AIS-catcher es GPL-3.0 y comparte con aiscatcher.org | Pago único: dAISy US$75, dAISy 2+ US$119 (Wegmatt/reach.dog), más antena VHF marina | Hardware propio | [dAISy](https://reach.dog/shop/wegmatt/products/daisy-2-dual-channel-ais-receiver-with-nmea-0183), [AIS-catcher](https://github.com/jvde-github/AIS-catcher) |
| **Global Fishing Watch**, conjunto «AIS vessel presence» | **Mundial, todos los tipos de buque**; desde el 22-04-2026 su AIS viene de Kpler (satélite y tierra) | **72 a 96 horas** de atraso (sus propias páginas no coinciden) | **Agregado**: horas de presencia por celda, una posición por buque por hora; filtros por bandera, tipo y velocidad. **No da posiciones individuales** | API 4Wings (`public-global-presence:latest`), informes CSV/JSON; 50 000 pedidos por día, 1 500 000 por mes | 0 € con cuenta y clave | CC BY-NC 4.0, «noncommercial» solamente; citar «Powered by Global Fishing Watch»; la clave no va en una web pública | [conjunto](https://globalfishingwatch.org/platform-update/global-ais-vessel-presence-dataset/), [licencia y límites](https://globalfishingwatch.org/our-apis/documentation/docs/license-rate-limits), [cambio a Kpler](https://globalfishingwatch.org/platform-update/data-vendor-transition/) |
| **Kystverket** (Noruega) | Zona económica de Noruega, Svalbard y Jan Mayen. **Ningún paso nuestro** | Tiempo real | Completo (sin pesqueros < 15 m ni recreo < 45 m) | TCP crudo `153.44.253.27:5631` sin registro; API BarentsWatch con registro (14 días máx.) | 0 € | NLOD 2.0, sin registro para lo abierto | [Kystverket](https://www.kystverket.no/en/sea-transport-and-ports/ais/access-to-ais-data/), [BarentsWatch](https://developer.barentswatch.no/docs/AIS/live-ais-api) |
| **Digitraffic** (Finlandia) | Golfo de Finlandia. **Ningún paso nuestro** | Tiempo real | Completo | REST y MQTT, ya documentado en el ADR 0022 | 0 € | CC 4.0 BY | ADR 0022 |
| **DMA** (Dinamarca) | Aguas danesas (estrechos daneses). **Ningún paso nuestro** | Histórico «actualizado continuamente», sin atraso declarado; en vivo: hay que pedirlo (contacto de la agencia de emergencias danesa), sin precio publicado | Completo | Descarga CSV en zip, `aisdata.ais.dk` | 0 € el histórico | No se leyó la política de datos completa | [DMA](https://www.dma.dk/safety-at-sea/navigational-information/ais-data) |
| **NOAA / MarineCadastre** | Aguas de EE. UU. (sirve para la ruta `us_gulf_coast`, no para los pasos) | **Anual**: 2025 se publicó el 14-04-2026 (con corrección el 18-05-2026) | Puntos AIS a 1 minuto, trayectos, conteos | Descarga de archivos | 0 € | Datos públicos de EE. UU. (no se leyó la licencia en detalle) | [InPort 2025](https://www.fisheries.noaa.gov/inport/item/77594) |
| **Open Waters AIS** (`ais.openwaters.io`) | Comunitaria, **cobertura desconocida** | No dice | Posiciones; algunas búsquedas piden token de aportante | Servidor MCP, sin clave, 100 grados² por consulta anónima | No dice | No se encontraron términos | [listado](https://glama.ai/mcp/connectors/io.openwaters/ais) |

### Pago

| Fuente | Cobertura | Latencia | Datos | API y límites | Precio (fecha y origen) | Términos | Fuente leída |
|---|---|---|---|---|---|---|---|
| **Datalastic** | Según un listado de terceros, **solo tierra**: mar abierto con posiciones de horas | En vivo (terrestre) | Posición; la consulta «Pro» agrega ETA, ATD y calado actual; histórico | REST; `vessel_inradius` con radio **≤ 50 millas náuticas**, **1 crédito por buque** encontrado, máx. 500 por respuesta; 600 pedidos por minuto (terceros) | Starter **€199/mes** (20 000 créditos), Experimenter €569 (80 000), Developer Pro+ **€679 (ilimitado)**; anual −10 %. Precios de un perfil de terceros del 11-07-2026: la página oficial no muestra los montos sin JavaScript. Prueba de 2 semanas | No leídos | [precios](https://datalastic.com/pricing/), [perfil de precios](https://apis.io/finops/datalastic/datalastic-finops/), [zona](https://apis.io/apis/datalastic/datalastic-zone-traffic-api/) |
| **MyShipTracking** | **Solo tierra** («powered exclusively by terrestrial AIS data») | En vivo (terrestre) | Simple o extendido | REST; «vessels in zone» por caja, **1 crédito por buque** (simple) o 3 (extendido), máx. 500; hasta 2000 pedidos por minuto | Página oficial sin montos; un tercero dice Basic **€90/mes** con 50 000 créditos (sin verificar). Prueba: 2000 monedas, 10 días | No leídos | [FAQ](https://api.myshiptracking.com/docs/faq), [zona](https://api.myshiptracking.com/docs/vessels-in-zone) |
| **VesselFinder** | Tierra; satélite aparte y más caro (5 o 10 créditos por posición, sus páginas no coinciden) | En vivo | Destino con UN/LOCODE, calado, ETA | REST por buque o flota; zona: no confirmado | Paquetes oficiales sin IVA: 5000 créditos **€175**, 10 000 €330, 20 000 €625, 50 000 €1470; 1 crédito por registro terrestre; vencen a los 12 meses | No leídos | [Vessel Positions API](https://vesselfinder.com/vessel-positions-api) |
| **Kpler / MarineTraffic** (absorbió a **Spire Maritime**) | **Mundial con satélite** | En vivo | Completo, con análisis de carga | API por créditos, flujo TCP, Kafka | **A cotizar con ventas**; no hay precio público. Spire: sus nombres viejos se dieron de baja en febrero y marzo de 2026 y sus APIs pasan a Kpler | No leídos | [estado Spire/Kpler](https://status.spire.com/incidents/m103wppsr7nl), [Kpler](https://www.kpler.com/) |

### Cuánto costaría el ritmo de hoy con una API paga por buque

Estimación, no medición: con ~1500 buques en zonas y rutas y una foto cada 15 minutos, serían 96 fotos por día × 1500 ≈ **144 000 créditos por día** (≈ 4,3 millones por mes). Ningún plan de créditos lo cubre; solo un plan **ilimitado** (Datalastic €679/mes) se acerca, y además las rutas grandes (por ejemplo el golfo Pérsico) piden varias consultas de 50 millas. Una API de zona tampoco filtra por tipo del lado del servidor (no confirmado): se pagan también los buques que después descartamos.

Solo los **8 pasos**, una foto por hora y ~500 buques (supuesto): 500 × 24 × 30 ≈ **360 000 créditos por mes**. Sigue fuera del Starter de €199 (20 000).

### Lo que ninguna fuente gratis da

- **Posiciones individuales en vivo en Ormuz, Bab el-Mandeb y Malaca con garantía.** Las gratis son o comunitarias (AISHub, sin garantía de que haya estación ahí) o agregadas y atrasadas (GFW), o de aguas europeas.
- **Satélite en vivo.** Solo pago (Kpler).

## Decisión (propuesta)

Una combinación, de menor a mayor costo. Cada paso se activa solo con el OK del dueño.

### 1. Base gratis con satélite, atrasada: Global Fishing Watch «AIS vessel presence»

- Por paso y por día, horas de presencia de buques, filtradas por tipo (carga y tanque si el filtro de GFW los separa: **se verifica antes**) y por velocidad. Atraso de 3 a 4 días.
- Reemplaza el «estado del paso» en vivo por un estado **diario con atraso**, y llena el hueco entre PortWatch (semanal, con una semana de atraso) y nada.
- `available_at` = hora en que nuestra descarga vio el dato, nunca el día del dato (igual que PortWatch en el ADR 0022).
- Pide cuenta y clave del dueño (`GFW_API_KEY` en el `.env` del Mac mini). La licencia dice «noncommercial»: lo revisa el dueño.

### 2. En vivo gratis, condicionado: receptor propio + AISHub

- El dueño compra un receptor (dAISy 2+ US$119, o un RTL-SDR con AIS-catcher) y una antena VHF, y lo pone donde vea **al menos 10 buques** de promedio. **Si el Mac mini no está cerca de la costa o de un río navegable, esta opción no sirve**: primero se mira el mapa de cobertura de AISHub y el tráfico local.
- Con la estación aprobada, AISHub da acceso a toda su red: un pedido por minuto. Un pedido sin caja trae todo; lo filtramos nosotros por paso y ruta. Eso calza con la foto de 15 minutos de hoy.
- **Antes de comprar** se verifica en el mapa de AISHub si hay estaciones cerca de Ormuz, Bab el-Mandeb, Suez, Malaca, Panamá y el Bósforo. Si no hay, el receptor solo da la costa propia y no vale la pena.

### 3. Pago solo si 1 y 2 no alcanzan

- **Primero una prueba gratis** de Datalastic (2 semanas) y de MyShipTracking (10 días), con la clave del dueño, para medir cuántos buques ve cada una en cada paso. Sin esa medición no se paga.
- Si el dueño quiere vivo en los pasos y las gratis no lo dan: **Datalastic Starter €199/mes** con pocas fotos (por ejemplo, los 8 pasos cada pocas horas; ajustable en `config/`), o **Developer Pro+ €679/mes** para mantener la foto cada 15 minutos.
- Satélite en vivo (Kpler): solo con cotización y si el dueño lo pide; no hay precio público.

### 4. Descartadas

- **Kystverket, Digitraffic, DMA, NOAA:** gratis, pero no cubren ningún paso nuestro. Quedan solo para probar la tubería sin clave o para estudios históricos.
- **VesselFinder:** créditos más caros que Datalastic para el mismo uso (€175 por 5000 registros).
- **Open Waters:** proyecto chico, cobertura desconocida. Se vuelve a mirar en unos meses.
- **Scrapear** MarineTraffic, VesselFinder o similares: no (igual que el ADR 0022).

## Cómo se construye (después de aprobar, no antes)

1. **Fuente intercambiable.** Hoy `Tracker.feed` interpreta el JSON de AISStream. Se separa el lector de cada fuente (AISStream, AISHub, GFW o una paga) de lo común (`zone_for`, submuestreo, `classify`, guardado). Cada lector produce `Static` y `AisPosition`; los contratos `ais_position.v1` y `ais_vessel_static.v1` no cambian. Se agrega en `config/chokepoints.toml` `[ais] source = "aisstream" | "aishub" | ...` validado al arrancar. Para GFW, que es agregado, una tabla y un contrato nuevos (`chokepoint_presence_day.v1`), con su migración.
2. **AISHub:** pedido REST cada `poll_seconds` (≥ 60), con `format=1` y `output=json`, filtrado local por zonas. Clave en `.env` (`AISHUB_USERNAME`), valor falso en `.env.example`.
3. **GFW:** ingesta diaria con su `available_at`, después de verificar los tipos de buque del filtro.
4. **Estado del paso:** `status.py` ya marca «sin datos» cuando la fuente cae (`stale_minutes`); no hay que tocarlo para el corte. Con una fuente nueva se rehace la línea base (`baseline_days` = 14), porque la cobertura cambia: **no se mezcla la mediana de AISStream con la de otra fuente** (cada fila guarda su fuente).
5. Fila en `docs/analysis/registro-de-resultados.csv` solo si alguna vez se usa para un estudio; hoy es contexto, no suma al puntaje.

## Plan de migración antes del 31-12-2026

| Fecha (UTC) | Paso | Quién |
|---|---|---|
| 01-12 al 05-12 | El dueño decide (ver abajo). Si aprueba GFW, crea la cuenta y la clave | Dueño |
| 05-12 al 12-12 | Fuente intercambiable en `chokepoints` (AISStream sigue andando). Ingesta de GFW si se aprobó | Agente |
| 05-12 al 15-12 | Si se eligió receptor: compra, instalación y alta en AISHub (la aprobación de la estación puede demorar) | Dueño |
| 12-12 al 20-12 | Pruebas gratis de Datalastic y MyShipTracking, **solo si** el dueño quiere vivo en los pasos y las gratis no lo dan | Dueño (clave) y agente (medición) |
| 20-12 al 30-12 | Doble corrida: AISStream y la fuente nueva a la vez, comparando buques por paso | Agente |
| 31-12 | AISStream se apaga. El servicio pasa a la fuente nueva, o queda en «sin datos» si no hay ninguna | — |

Lo guardado de AISStream hasta el 31-12 se queda (retención de `retention_days`), con su fuente anotada.

## Vuelta atrás

- `[ais] source` en la config: se vuelve a la fuente anterior cambiando una línea, sin tocar datos.
- Si ninguna fuente en vivo funciona, el servicio `com.cfdstrader.ais` se apaga y el globo muestra «sin datos» con desde cuándo. PortWatch (semanal) y GDELT siguen como hoy.
- Un plan pago se cancela al final del mes; los datos ya guardados se quedan si sus términos lo permiten (a revisar por el dueño antes de pagar).

## Alternativas consideradas

- **Quedarse sin AIS en vivo** (solo PortWatch y GDELT): costo cero, pero se pierde el estado diario de los pasos. Es lo que pasa si el dueño no elige nada.
- **Solo pago desde el arranque** (Datalastic ilimitado o Kpler): resuelve cobertura, pero va contra «gratis primero» y cuesta €679/mes o más sin haber medido nada.
- **Solo receptor propio sin AISHub:** ve solo la costa propia, no los pasos.

## Riesgos y consecuencias

- **AISHub no garantiza cobertura en los pasos**: puede haber huecos justo en Bab el-Mandeb u Ormuz.
- **GFW llega con 3 a 4 días de atraso** y es agregado: sirve para contexto diario, no para «qué pasa ahora».
- **Cambio de fuente = cambio de cobertura**: los conteos de antes y después del 31-12 no son comparables sin recalcular la línea base.
- **Precios de terceros** (Datalastic, MyShipTracking) sin confirmar en la página oficial: se confirman en la prueba, antes de pagar.

## Pendiente del dueño

1. **Elegir** cuáles de los pasos 1, 2 y 3 aprueba (puede ser ninguno: queda solo PortWatch y GDELT).
2. Si aprueba GFW: crear cuenta y clave en <https://globalfishingwatch.org/our-apis/>, leer y decidir sobre los términos (no comercial), y poner `GFW_API_KEY` en el `.env` del Mac mini.
3. Si aprueba el receptor: decir dónde está el Mac mini (¿ve buques?), comprar el receptor y la antena (US$119 más antena), y darse de alta en AISHub (los términos los acepta el dueño).
4. Si quiere vivo pago: autorizar las pruebas gratis de Datalastic y MyShipTracking (cuenta y clave del dueño) y, después de la medición, decidir si paga €199 o €679 por mes.
5. Dejar el OK en #1078 con sus palabras y la fecha.
