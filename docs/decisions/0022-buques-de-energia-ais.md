# 0022 – Posiciones AIS de buques de energía (petroleros, metaneros, GLP)

- **Estado:** propuesta
- **Fecha:** 2026-11-30
- **Aprobada por:** pendiente. Mientras el dueño construya solo, la aprueba el dueño (`CLAUDE.md`, modo de un solo constructor). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #902. Globo de la UI: #903.
- **Relacionados:** [ADR 0003](0003-modelo-adaptativo-y-contexto.md) §C (el contexto se mide antes de sumar al puntaje), [ADR 0021](0021-eia-energia-semanal.md) (energía semanal de la EIA, hermano), épica #707.

## Contexto

Pedido del dueño (30-11-2026): «si llegas a conseguir los buques de energia en vivo. Quiero que uses este UI para ponerlos.» El UI es un globo de rutas (#903) en la pestaña Energía.

Las posiciones de buques salen del **AIS** (Automatic Identification System). Cada buque emite su MMSI, posición, rumbo y velocidad. Cada tanto emite también sus datos fijos: nombre, IMO, tipo, calado y destino declarado. Hay que elegir una fuente **gratuita**, leer sus términos y fijar desde cuándo vale cada dato.

Como todo el contexto (ADR 0003 §C), estos datos **se registran y se muestran, pero no suman al puntaje** hasta validarse con un estudio propio pre-registrado.

### Lo que se comprobó el 30-11-2026

Lectura de las páginas oficiales. **No se creó ninguna cuenta ni clave, no se aceptaron términos y no se llamó a ninguna API.**

| Fuente | Registro | Términos | Límites | Cobertura | Tipo de buque | Fuente leída |
|---|---|---|---|---|---|---|
| **AISStream.io** | Clave gratis: "Sign in with GitHub and create an API key in Account." | **No hay página de términos de uso.** Solo una política de privacidad (datos personales del usuario). El repositorio de modelos es MIT, pero eso cubre el código, no los datos. | 3 conexiones por IP y 3 por cuenta, 1 cambio de suscripción por segundo, hasta 200 MMSI en el filtro, "no SLA or uptime guarantee". Desde septiembre de 2026, límite de ancho de banda por usuario en conexiones sin comprimir. | Mundial ("global network" de estaciones AIS) | Sí: el mensaje `ShipStaticData` trae `Type`, `Name`, `ImoNumber`, `Destination`, `MaximumStaticDraught`, `Eta` | [inicio](https://aisstream.io/), [documentación](https://aisstream.io/documentation), [privacidad](https://aisstream.io/privacypolicy), [modelos](https://github.com/aisstream/ais-message-models) (`docs/ShipStaticData.md`) |
| **Digitraffic (Fintraffic, Finlandia)** | No pide clave. Registrar la aplicación es opcional, para que avisen si hay exceso. Se pide el encabezado `Digitraffic-User` (sube el cupo) y `Accept-Encoding: gzip` (obligatorio; sin él responde 406). | "Fintraffic's open data is licensed under the Creative Commons 4.0 By license." Cita: "Source: Fintraffic / digitraffic.fi, license CC 4.0 BY." | Sin el encabezado: 60 pedidos por minuto por IP; MQTT: 5 conexiones por minuto por IP; 429 al pasarse. | Aguas de Finlandia (incluye el golfo de Finlandia, paso de los petroleros que salen de Primorsk y Ust-Luga) | Sí: `type`, `name`, `destination`, `imo`, `draught`, `eta` | [tráfico marítimo](https://www.digitraffic.fi/en/marine-traffic/), [términos](https://www.digitraffic.fi/en/terms-of-service/), [instrucciones](https://www.digitraffic.fi/en/support/instructions/) |
| **AISHub** | Hay que **aportar un receptor AIS propio** (≥10 buques y 90 % de disponibilidad en 7 días) | No se pueden pasar los datos crudos a otros. Mostrar exige citar "Data: AISHub contributors". | 1 pedido por minuto | Mundial, comunitaria | Sí (`TYPE` 80–89 = buque tanque) | [inicio](https://www.aishub.net/), [términos](https://www.aishub.net/terms), [API](https://www.aishub.net/api) |
| **Autoridad Marítima de Dinamarca (DMA)** | En vivo: **pago** (abono anual). Histórico: gratis | El receptor responde por el uso; prohibido combinar datos para identificar personas | — | Aguas danesas | No confirmado | [AIS data](https://www.dma.dk/safety-at-sea/navigational-information/ais-data), [política](https://www.dma.dk/safety-at-sea/navigational-information/ais-data/ais-data-management-policy) |
| **NOAA / BOEM MarineCadastre** | — | No verificado (la página solo carga con JavaScript) | — | EE. UU., histórico | — | [vessel traffic](https://hub.marinecadastre.gov/pages/vesseltraffic) |
| **Kystverket (Noruega)** | — | No verificado (la página respondió 404) | — | — | — | — |
| **EIA / IEA** | — | La EIA no publica posiciones de buques en su portada ni en Open Data; publica análisis de los pasos estrechos (chokepoints) | — | — | — | [EIA](https://www.eia.gov/) |

### Lo que el AIS **no** dice

- **El tipo AIS no separa crudo, GNL y GLP.** Los códigos 80–89 significan "buque tanque", con 81–84 por categoría de carga peligrosa. Para separar un metanero de un petrolero hace falta un registro de buques, y los buenos son pagos. Este ADR **no infiere** la carga por el nombre ni por el tamaño: muestra "buque tanque" y el destino declarado.
- **El destino es texto libre** que escribe la tripulación. Puede estar vacío, mal escrito o desactualizado.
- **Huecos en mar abierto.** Las redes gratuitas usan estaciones en tierra: cubren costas, puertos y pasos estrechos, no el medio del océano.
- **Buques que apagan el AIS** (la "flota oscura") no aparecen. La falta de un buque no prueba nada.

## Decisión (propuesta)

### 1. Fuente

- **Principal: AISStream.io**, porque es la única gratuita y mundial sin aportar un receptor. **Condición:** al registrarse, el dueño confirma que el uso previsto (guardar una muestra y mostrarla en una terminal privada de estudio) está permitido. Como no hay términos publicados, lo más seguro es preguntarles por escrito antes de guardar nada (ver "Pendiente del dueño").
- **Secundaria, sin clave: Digitraffic** para el golfo de Finlandia (CC BY 4.0, con cita). Sirve para probar la tubería sin registro y cubre una ruta real de exportación de crudo.
- **Descartadas por ahora:** AISHub (pide un receptor propio), DMA en vivo (pago), MarineCadastre (histórico de EE. UU., términos sin verificar), Kystverket (sin verificar).

### 2. Qué se guarda

- Solo buques con `Type` entre **80 y 89** (buques tanque).
- Solo dentro de **zonas configuradas** en `config/` (puertos de carga y pasos estrechos: por ejemplo Ormuz, Bab el-Mandeb, Suez, Malaca, Gibraltar, el Bósforo, los estrechos daneses, el golfo de Finlandia y la costa del golfo de México). AISStream exige de todos modos una lista de rectángulos (`BoundingBoxes`).
- Por buque y zona, **una posición cada N minutos** (N en `config/`, propuesta 15). Campos: MMSI, IMO, nombre, tipo, latitud, longitud, velocidad, rumbo, calado declarado, destino declarado, hora AIS y hora de recepción.
- **Tamaño:** se mide en la prueba chica antes de dejarlo corriendo. Cota superior: buques en zona × (60 / N) × 24 filas por día. Si pasa lo razonable, se sube N o se achican las zonas.

### 3. Hora de disponibilidad, sin mirar el futuro (`CLAUDE.md` §5b)

- `available_at` = **hora UTC en que nuestro proceso recibió el mensaje**. Nunca la hora AIS: un mensaje puede llegar tarde o repetido.
- Se guarda también la hora AIS (`observed_at`) para ver el atraso. Si el atraso supera un umbral configurable, el dato se marca como viejo.
- No hay revisiones: un mensaje recibido no cambia. Un dato fijo nuevo (calado, destino) es una fila nueva con su propia `available_at`.
- Un backtest que use estos datos en la vela `t` solo ve filas con `available_at` ≤ cierre de `t`.

### 4. Privacidad

- MMSI, IMO, nombre y destino son **datos públicos de navegación** que el buque emite para la seguridad marítima.
- **No se guarda nada de personas:** ni tripulación, ni indicativo de llamada combinado con otras fuentes para identificar a alguien, ni datos de embarcaciones de recreo (quedan fuera porque no son tipo 80–89).
- No se publica nada hacia afuera: la terminal es privada.

### 5. Para qué sirve en el estudio

- **Contexto del mercado de energía:** cuántos buques tanque hay en cada zona, cuántos esperan frente a un puerto de carga y qué destinos declaran. Se muestra en el globo de la pestaña Energía (#903) junto a los inventarios de la EIA (ADR 0021).
- **Nunca una señal sin validar.** Cualquier uso en el puntaje pide su propio estudio pre-registrado, con su fila en el presupuesto global de error (`docs/analysis/registro-de-resultados.md`).
- La UI no calcula nada: muestra lo que entrega el motor.

### 6. Cómo se construye (después de aprobar, no antes)

1. Contrato en `contracts/` (posición y datos fijos del buque, con `available_at` y `observed_at`).
2. Ingesta en `intelligence/` (Python), con zonas, tipos y N en `config/`, validados al arrancar. Clave en `.env` como `AISSTREAM_API_KEY`, documentada con un valor falso en `.env.example`. La conexión es por WebSocket desde el servidor: AISStream dice "Direct browser connections are not permitted".
3. Tabla en PostgreSQL y ruta de lectura en el gateway.
4. El globo cambia de "ejemplo" a los datos reales solo cuando la ruta responde.

## Alternativas consideradas

- **Pagar un proveedor comercial** (MarineTraffic, Kpler, Vortexa): separan crudo, GNL y GLP y cubren el mar abierto por satélite. Se descarta por ahora: el proyecto paga solo si hace falta y con el OK del dueño.
- **AISHub con un receptor propio:** un receptor en tierra cuesta poco, pero solo vería la costa cercana al Mac mini. No sirve para rutas de energía.
- **Solo Digitraffic:** gratis y sin registro, pero solo cubre Finlandia.
- **No hacer nada en vivo y mostrar solo rutas de ejemplo:** es el estado actual del globo hasta que se apruebe este ADR.

## Riesgos y consecuencias

- **Términos sin publicar (AISStream).** Si no permiten guardar, se muestra solo en vivo sin guardar, o se usa solo Digitraffic. No se guarda nada hasta tener la respuesta por escrito.
- **Servicio sin garantía.** AISStream no promete disponibilidad. El globo debe decir "sin datos" cuando falla, nunca inventar.
- **Datos incompletos por diseño** (huecos en mar abierto, AIS apagado, destino libre). La UI lo dice al lado del globo.
- **Cupo:** 3 conexiones por cuenta alcanzan para una ingesta. Corre solo en el Mac mini (`docs/guides/trabajo-en-paralelo.md`).

## Pendiente del dueño al aprobar

1. Entrar a <https://aisstream.io/>, **Sign in with GitHub**, y leer lo que muestre el registro. Si aparecen términos, aceptarlos es decisión del dueño.
2. Como no hay términos publicados, escribirles (el contacto está en su sitio) y preguntar si se puede **guardar una muestra** de posiciones de buques tanque para uso privado de estudio. Guardar la respuesta en el Issue #902.
3. En **Account**, crear la clave y ponerla en el `.env` del Mac mini como `AISSTREAM_API_KEY`. Nunca en el repo ni en un Issue.
4. Aprobar o cambiar: las zonas, N = 15 minutos y el uso de Digitraffic como secundaria.
5. Dejar el OK en #902 con sus palabras y la fecha.
