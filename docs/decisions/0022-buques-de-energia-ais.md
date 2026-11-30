# 0022 – Buques de energía y pasos estrechos: IMF PortWatch y AIS

- **Estado:** aprobada (fases 1 y 2) por el dueño el 30-11-2026
- **Fecha:** 2026-11-30
- **Aprobada por:** el dueño, 30-11-2026 (ver «Decisión del dueño» al final). Mientras el dueño construya solo, la aprueba el dueño (`CLAUDE.md`, modo de un solo constructor). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #902. Globo de la UI: #903.
- **Relacionados:** [ADR 0003](0003-modelo-adaptativo-y-contexto.md) §C (el contexto se mide antes de sumar al puntaje), [ADR 0020](0020-gdelt-eventos-y-noticias-globales.md) (eventos de GDELT, que ya se guardan), [ADR 0021](0021-eia-energia-semanal.md) (energía semanal de la EIA), épica #707.

## Contexto

Pedidos del dueño del 30-11-2026, textuales:

> «si llegas a conseguir los buques de energia en vivo. Quiero que uses este UI para ponerlos.»

> «mientras busca a ver si encontras una panera de agregar buques de petroleo en tiempo real y eso. Lo que sea gratis aunque tenga restraso. Y fijate si ya existe este sistema y si lo podemos copiar de alguien. [...] La idea es poder ver los problemas macroeconomicos y poder actuar con cautela o con certeza de lo que sea que este pasando. Tipo poder ver el estrecho de hormuz y puntos calientes en el mapa que sean super importantes.»

El UI es un globo de rutas (#903) en la pestaña Energía. Este ADR elige las fuentes **gratuitas** (con o sin retraso), lee sus términos y fija desde cuándo vale cada dato.

Una aclaración sobre «certeza»: ninguna de estas fuentes da certeza. Dan **conteos con retraso y huecos**. La terminal los muestra como contexto, con su hora y sus límites, nunca como señal sin validar (ADR 0003 §C, `CLAUDE.md` §5).

### Lo que se comprobó el 30-11-2026

Lectura de las páginas oficiales, con el navegador cuando la página solo carga con JavaScript. **No se creó ninguna cuenta ni clave, no se aceptaron términos y no se descargó ningún archivo de datos.** Las consultas de prueba a PortWatch fueron de metadatos (descripción y campos del conjunto).

#### Conteos diarios por paso estrecho: IMF PortWatch

| Punto | Dato | Fuente |
|---|---|---|
| Qué es | "Daily transit calls and estimates of transit trade volumes (in metric tons) for 28 chokepoints around the world." Hecho por el FMI con la Universidad de Oxford a partir de señales AIS | Ítem `Daily_Chokepoints_Data` (id `3da2b9ca97684916b75c4013f95d18ab`) en ArcGIS; [Data & Methodology](https://portwatch.imf.org/pages/data-and-methodology) |
| Campos | `date`, `portid`, `portname`, `n_tanker`, `n_total`, `capacity_tanker` y lo mismo para contenedores, granel seco, carga general y ro-ro | Metadatos del servicio `Daily_Chokepoints_Data/FeatureServer/0` |
| Tránsito | Un tránsito cuenta cuando el buque cruza el límite del paso; uno que dura varios días cuenta una vez, con 48 horas antes de volver a contar el mismo buque | Descripción del ítem |
| Volumen | Estimado: la carga del buque (por su calado y medidas) por su porte bruto. **Es una estimación del FMI**, no un dato aduanero | Ídem |
| Frecuencia | "Updated Weekly, Tuesdays 9 AM ET" | Data & Methodology |
| Revisiones | Sí, y frecuentes: por ejemplo, en agosto y julio de 2026 se revisaron las series por buques nuevos y más controles de AIS falso; en marzo de 2026 se cambió el límite de Ormuz (`chokepoint6`) | Data & Methodology |
| Huecos conocidos | De marzo a julio de 2024 bajó la cobertura AIS en el Bósforo y el sudeste asiático; se completó en octubre de 2024 | Ídem |
| Descarga | Sin registro. Descarga del conjunto entero en CSV desde ArcGIS Hub (`https://hub.arcgis.com/api/download/v1/items/3da2b9ca97684916b75c4013f95d18ab/csv?redirect=true&layers=0`, responde con redirección). El servicio de consultas `https://services9.arcgis.com/weJ1QsnbMYJlCHdG/arcgis/rest/services/Daily_Chokepoints_Data/FeatureServer/0/query` existe, pero el 30-11-2026 respondió `400 Invalid URL` a todas las consultas de prueba | Página del conjunto en PortWatch; prueba con `curl` |
| Licencia | El ítem remite a los términos del FMI. Para "published statistical data" del FMI rigen términos especiales: reutilización libre con cita "Source: International Monetary Fund, Database Name, <<link to the dataset>>", sin alterar los datos y diciendo si se transformaron. El texto general limita la descarga "systematic" del contenido, pero los datos estadísticos tienen ese régimen propio | [Copyright and Usage del FMI](https://www.imf.org/en/about/copyright-and-terms) |
| Otros conjuntos | Actividad diaria de 2065 puertos (misma frecuencia) y "Disruptions" (desastres de GDACS y tensiones geopolíticas cruzados con puertos y pasos) | Data & Methodology |

#### Posiciones de buques en vivo (AIS)

| Fuente | Registro | Términos | Límites | Cobertura | Tipo de buque | Fuente leída |
|---|---|---|---|---|---|---|
| **AISStream.io** | Clave gratis: "Sign in with GitHub and create an API key in Account." | **No hay página de términos de uso.** Solo una política de privacidad. El repositorio de modelos es MIT, pero eso cubre el código, no los datos | 3 conexiones por IP y 3 por cuenta, 1 cambio de suscripción por segundo, hasta 200 MMSI en el filtro, "no SLA or uptime guarantee". Desde septiembre de 2026, límite de ancho de banda por usuario en conexiones sin comprimir. "Direct browser connections are not permitted" | Mundial, estaciones en tierra | Sí: `ShipStaticData` trae `Type`, `Name`, `ImoNumber`, `Destination`, `MaximumStaticDraught`, `Eta` | [inicio](https://aisstream.io/), [documentación](https://aisstream.io/documentation), [privacidad](https://aisstream.io/privacypolicy), [modelos](https://github.com/aisstream/ais-message-models) |
| **Digitraffic (Fintraffic, Finlandia)** | No pide clave. Registrar la aplicación es opcional. Se pide el encabezado `Digitraffic-User` y `Accept-Encoding: gzip` (sin él responde 406) | "Fintraffic's open data is licensed under the Creative Commons 4.0 By license." Cita: "Source: Fintraffic / digitraffic.fi, license CC 4.0 BY." | Sin el encabezado: 60 pedidos por minuto por IP; MQTT: 5 conexiones por minuto por IP | Aguas de Finlandia (incluye el golfo de Finlandia, paso de los petroleros que salen de Primorsk y Ust-Luga) | Sí | [tráfico marítimo](https://www.digitraffic.fi/en/marine-traffic/), [términos](https://www.digitraffic.fi/en/terms-of-service/), [instrucciones](https://www.digitraffic.fi/en/support/instructions/) |
| **Global Fishing Watch** | Cuenta y clave; aceptar términos | "noncommercial use only" bajo CC BY-NC 4.0; cita "Powered by Global Fishing Watch."; la clave no va en una web pública | 50 000 pedidos por día, 1 500 000 por mes | Mundial, AIS por satélite y tierra; "AIS vessel presence" de todos los tipos | Sí | [APIs](https://globalfishingwatch.org/our-apis/), [licencia y límites](https://globalfishingwatch.org/our-apis/documentation/docs/license-rate-limits) |
| **AISHub** | Hay que **aportar un receptor AIS propio** | No se pueden pasar los datos crudos a otros; mostrar exige "Data: AISHub contributors" | 1 pedido por minuto | Mundial, comunitaria | Sí | [términos](https://www.aishub.net/terms), [API](https://www.aishub.net/api) |
| **Autoridad Marítima de Dinamarca** | En vivo: **pago**. Histórico: gratis | Prohibido combinar datos para identificar personas | — | Aguas danesas | No confirmado | [AIS data](https://www.dma.dk/safety-at-sea/navigational-information/ais-data) |
| **EMODnet** (densidad de rutas) | — | "Data are free and free of any restrictions" | — | Aguas de la UE, **mensual** (rutas por km² por mes) | No aplica | [Human Activities](https://emodnet.ec.europa.eu/en/human-activities) |
| **NOAA / MarineCadastre**, **Kystverket** | — | No verificados (página solo con JavaScript, 403 y 404) | — | — | — | — |
| **EIA / IEA** | — | La EIA no publica posiciones de buques; publica análisis de los pasos estrechos | — | — | — | [EIA](https://www.eia.gov/) |

#### Lo que estas fuentes **no** dicen

- **El tipo AIS no separa crudo, GNL y GLP.** Los códigos 80–89 son "buque tanque". PortWatch tampoco: su categoría es `tanker`. Separar un metanero de un petrolero pide un registro de buques, y los buenos son pagos. Este ADR **no infiere** la carga.
- **El destino AIS es texto libre** que escribe la tripulación.
- **Huecos en mar abierto** (redes en tierra) y **buques con el AIS apagado** (la "flota oscura"). La falta de un buque no prueba nada.
- **PortWatch llega con una semana de atraso y se revisa.** Un valor de la semana pasada puede cambiar.

### Proyectos que ya hacen esto (¿se puede copiar?)

Búsqueda en GitHub del 30-11-2026:

- **[koala73/worldmonitor](https://github.com/koala73/worldmonitor)** (unas 91 000 estrellas, activo). Tablero de inteligencia global con pasos estrechos, rastreador de Ormuz y buques. Usa justo **IMF PortWatch** (conteos semanales por paso) y **AISStream** (conteo en vivo por un relé WebSocket del lado del servidor). Su licencia es **AGPL-3.0**: copiar su código obligaría a publicar el nuestro con la misma licencia si se sirve en red. **No se copia código.** Sirve como confirmación de que la combinación PortWatch + AISStream funciona y de la forma de pedir los datos.
- Otros: [Virgile-Roumens/tankers-tracker](https://github.com/Virgile-Roumens/tankers-tracker) y [Kzamd2014/tracker](https://github.com/Kzamd2014/tracker) (petroleros en Ormuz con AIS), [abd2467/chokepoint-rerouting](https://github.com/abd2467/chokepoint-rerouting) (PortWatch). Todos chicos y **sin licencia**: sin licencia no se puede reutilizar nada.
- **No se scrapean** MarineTraffic, VesselFinder ni sitios parecidos.

Conclusión: no hay un sistema con licencia compatible (MIT, Apache o BSD) que convenga copiar. Se construye propio, en las capas del proyecto, con las mismas fuentes públicas.

## Decisión (propuesta)

### 1. Fuentes, por fases

- **Fase 1, sin registro: IMF PortWatch.** Conteos diarios de buques tanque (`n_tanker`) y volumen estimado (`capacity_tanker`) en los pasos estrechos de energía. Semanal, con atraso. Es la base de los "puntos calientes".
- **Fase 1, ya guardado: eventos de GDELT** (ADR 0020, tabla `gdelt_events`) cerca de cada paso, como capa de "tensión": cuántos eventos de conflicto (códigos CAMEO de conflicto) hubo en un radio configurado en los últimos días. Lo calcula Python, con su propio estudio antes de usarlo para algo más que mostrarlo.
- **Fase 2, con clave del dueño: AISStream.io** para buques tanque en vivo dentro de zonas chicas alrededor de los pasos. **Condición:** confirmar por escrito que se puede guardar una muestra (no hay términos publicados).
- **Opcional sin clave: Digitraffic** (golfo de Finlandia) para probar la tubería AIS sin registro.
- **Descartadas por ahora:** Global Fishing Watch (pide cuenta y es no comercial; queda como alternativa si AISStream no sirve), AISHub (receptor propio), DMA en vivo (pago), EMODnet (mensual, solo UE), NOAA y Kystverket (sin verificar).

### 2. Pasos estrechos (capa fija del globo)

Ormuz, Bab el-Mandeb, Suez y el oleoducto SUMED, Malaca, Panamá, el Bósforo, el cabo de Buena Esperanza y Dover. La lista, sus nombres en PortWatch (`portname` y `portid`) y el radio de cada zona van en `config/`, validados al arrancar.

### 3. Qué se guarda

- **PortWatch:** por paso y día, `n_tanker`, `n_total`, `capacity_tanker`, la fecha del dato y la hora de descarga. Unas 28 × 365 filas por año: chico.
- **GDELT:** nada nuevo; el conteo se calcula sobre `gdelt_events`.
- **AIS (fase 2):** solo `Type` entre 80 y 89, solo dentro de las zonas, una posición por buque cada N minutos (N en `config/`, propuesta 15). Campos: MMSI, IMO, nombre, tipo, posición, velocidad, rumbo, calado y destino declarados, hora AIS y hora de recepción. El tamaño se mide en una prueba chica antes de dejarlo corriendo.

### 4. Hora de disponibilidad, sin mirar el futuro (`CLAUDE.md` §5b)

- **PortWatch:** `available_at` = la hora en que **nuestra descarga** vio la fila por primera vez. Nunca la fecha del día del dato: el día 10 se publica recién el martes siguiente o más tarde. Una revisión es una fila nueva con su propia `available_at`; la vieja no se toca.
- **GDELT:** la regla del ADR 0020.
- **AIS:** `available_at` = hora UTC de recepción; la hora AIS se guarda como `observed_at`.
- Un backtest en la vela `t` solo ve filas con `available_at` ≤ cierre de `t`.

### 5. Privacidad

MMSI, IMO, nombre y destino son datos públicos de navegación. **No se guarda nada de personas** (ni tripulación, ni embarcaciones de recreo, que no son tipo 80–89). La terminal es privada; no se publica nada.

### 6. Para qué sirve en el estudio

- **Contexto del mercado de energía:** cuántos buques tanque pasaron por Ormuz esta semana frente a su promedio, si hay eventos de conflicto cerca, y, en vivo, cuántos hay en la zona. Se muestra en el globo de la pestaña Energía (#903) junto a la EIA (ADR 0021), con la hora de cada dato.
- **Probabilidades e incertidumbre, nunca certezas.** Ningún texto dice "va a subir el petróleo". Una caída de tránsitos se muestra como dato con su atraso.
- **Nunca una señal sin validar.** Cualquier uso en el puntaje pide su propio estudio pre-registrado, con su fila en el presupuesto global de error.
- La UI no calcula nada: comparaciones como "frente a su promedio" las calcula Python o el motor.

### 7. Cómo se construye (después de aprobar, no antes)

1. Contratos en `contracts/` (paso estrecho por día; posición de buque).
2. Ingesta de PortWatch en `intelligence/` (Python), semanal, después del martes 9 AM ET, con la descarga CSV del conjunto. Cita: "Source: International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates".
3. Conteo de GDELT por zona en `intelligence/`.
4. Ruta de lectura en el gateway; el globo cambia de "ejemplo" a datos reales solo cuando la ruta responde.
5. Fase 2 (AISStream) con la clave en `.env` como `AISSTREAM_API_KEY` y un valor falso en `.env.example`; conexión WebSocket desde el servidor, nunca desde el navegador. Corre solo en el Mac mini.

## Alternativas consideradas

- **Copiar WorldMonitor:** licencia AGPL-3.0, incompatible con mantener el proyecto privado si se sirve en red. Se descarta copiar código; se usa como referencia de qué fuentes funcionan.
- **Pagar un proveedor** (Kpler, Vortexa, MarineTraffic): separan crudo y GNL y ven el mar abierto. Se descarta por ahora: se paga solo si hace falta y con el OK del dueño.
- **Solo AIS en vivo, sin PortWatch:** más inmediato, pero pide clave, no tiene términos publicados y deja huecos. PortWatch da la serie larga y comparable.
- **Solo rutas de ejemplo:** es el estado actual del globo hasta que se apruebe este ADR.

## Riesgos y consecuencias

- **PortWatch revisa y se atrasa.** Se guarda cada versión con su `available_at`.
- **La API de consultas de PortWatch falló el 30-11-2026** (`400 Invalid URL`). La ingesta usa la descarga CSV y avisa si falla; no inventa.
- **Términos de AISStream sin publicar.** No se guarda nada de AIS hasta tener la respuesta por escrito.
- **Datos incompletos por diseño.** La UI lo dice al lado del globo.

## Pendiente del dueño al aprobar

1. Aprobar la **fase 1** (PortWatch y el conteo de GDELT): no pide registro ni clave.
2. Para la **fase 2**: entrar a <https://aisstream.io/>, **Sign in with GitHub**, leer lo que muestre el registro (aceptarlo es decisión del dueño), escribirles para confirmar que se puede guardar una muestra para uso privado de estudio, crear la clave en **Account** y ponerla en el `.env` del Mac mini como `AISSTREAM_API_KEY`. Nunca en el repo ni en un Issue.
3. Aprobar o cambiar la lista de pasos estrechos, los radios y N = 15 minutos.
4. Dejar el OK en #902 con sus palabras y la fecha.

## Decisión del dueño (30-11-2026)

Cita textual, escrita por el dueño en la conversación con su agente (Claude Code de Alexei): «Apruebo el ADR 0022 y tambien la fase 1 y 2 completamente».

- **Fase 1 aprobada:** IMF PortWatch (tránsitos diarios de buques tanque por los pasos estrechos) más los eventos de GDELT que ya se guardan.
- **Fase 2 aprobada:** AIS en vivo con AISStream. Sigue valiendo lo que este ADR pide para la fase 2: la clave la crea el dueño (`AISSTREAM_API_KEY` en `.env`), y no se guarda nada de AISStream hasta tener por escrito que se puede guardar una muestra.
- Nada de esto habilita dinero real ni órdenes reales.


## Permiso de AISStream para guardar datos (30-11-2026)

El dueño pegó en la conversación con su agente el texto que, según confirmó, le mandó AISStream («Lo mandaron ellos así», en un multiple choice). Cita textual de las partes que importan:

> «AISSTREAM – DATA USAGE AND API AUTHORIZATION STATEMENT. Date: November 30, 2026. Time: 7:14 PM (CET).»
>
> «The intended use includes the storage of historical vessel positions, vessel movement records, tracking information, and related AIS data, in accordance with the applicable license, API usage policies, and authorized permissions.»
>
> «All activities must remain within the scope of the license and API access actually granted by AISStream.»
>
> «Issuing Organization: AISStream. Authorization Status: Accepted»

**Nota:** el mismo texto dice también que la autorización «is requested and subject to confirmation» y que todo queda sujeto a «the applicable AISStream licensing terms», que AISStream no publica. Se toma como permiso porque el estado dice «Accepted» y el dueño confirmó que lo envió AISStream. Si AISStream pidiera otra cosa, se deja de guardar y se borra lo guardado.

Con esto se habilita la fase 2: guardar posiciones de buques tanque cerca de los pasos estrechos, con tope de disco y retención configurables. La clave (`AISSTREAM_API_KEY`) está en el `.env` del Mac mini.
