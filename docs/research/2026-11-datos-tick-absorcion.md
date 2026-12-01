# Datos de trades uno por uno (tick by tick) para la absorción (noviembre 2026)

- **Issue:** #982 (lección 11.4, `docs/academia/nivel-11-4-absorcion.md`; detector pedido en #916)
- **Pedido del dueño (30-11-2026):** «Investigá opciones gratis». Fuentes gratis o ya pagas, con los términos de uso leídos y los límites y costos verificados en páginas oficiales.
- **Cómo se hizo:** solo lectura de páginas públicas el **30-11-2026**. No se creó ninguna cuenta, no se aceptaron términos, no se pidió ninguna key, no se bajaron datos y no se llamó a ninguna API de datos. No se leyó la cuenta de IBKR.
- **Propuesta de decisión:** [ADR 0023](../decisions/0023-datos-tick.md).

## Qué hace falta

El criterio de los trades grandes de la lección 11.4 necesita, por cada operación de la bolsa:

1. la **hora exacta** (al menos al segundo; para ordenar los trades dentro de una ventana de 60 s, mejor más fina),
2. el **precio**,
3. el **tamaño** (contratos),
4. el **lado del agresor** (quién cruzó el spread: comprador o vendedor).

Instrumentos: **ES, NQ y YM** (CME) y, si se puede, **FDAX** (Eurex) para DE40.

Hoy hay barras de 1 minuto de Databento (ADR 0011) y velas de IG sin volumen. Con barras no se ven trades individuales.

## Resumen

| Opción | Lado del agresor | Hora | Historia | Costo | Licencia / guardado | Esfuerzo |
|---|---|---|---|---|---|---|
| **A. Databento `trades` o `tbbo` (histórico)** | **Sí**, campo `side` | Nanosegundos | CME desde 2010; Eurex desde 2025-03-10 | Por uso, sale del **crédito gratis que queda** (unos USD 24, a confirmar en el portal). El costo exacto se mide gratis con `get_cost` | Uso personal del histórico: **no encontrado** (misma pregunta abierta que ADR 0011) | Bajo: el importador de ADR 0011 ya existe; falta el esquema nuevo y una tabla |
| **B. IBKR `reqHistoricalTicks` (histórico)** | **No** hay campo. Se infiere con `BID_ASK` aparte | `time` «UNIX timestamp» (la doc no dice la resolución) | 3 años | CME L1 no profesional: **USD 1,55/mes** (exento con USD 20 de comisiones/mes). Requisitos de cuenta abajo | No leída (el acuerdo se acepta al suscribirse) | Medio-alto: 1.000 ticks por pedido, ritmo limitado, inferir el lado |
| **C. IBKR `reqTickByTickData` (en vivo, grabar)** | **No** hay campo. Se infiere con `BidAsk` en paralelo | Igual que B | Solo desde que se empieza a grabar | Igual que B (misma suscripción L1) | Igual que B | Medio: proceso siempre prendido en el Mac mini |
| **D. Fuentes gratis (bolsa, académicas)** | — | — | — | — | No se encontró ninguna gratis con licencia clara | — |

**Recomendación** (detalle en el ADR): **A** con una muestra chica (algunas semanas de ES, después NQ, YM y FDAX), pagada con el crédito gratis que queda y **solo después** de medir el costo exacto con la metadata gratis. B y C quedan como plan B, porque no traen el lado del agresor y dependen de requisitos de la cuenta de IBKR que no están verificados.

## A. Databento: esquemas `trades` y `tbbo`

| Punto | Dato | Fuente (leída el 30-11-2026) |
|---|---|---|
| Qué trae `trades` | «Trades provides every trade event.» Es un subconjunto de MBO, lo que se suele llamar *time and sales* | [Trades](https://databento.com/docs/schemas-and-data-formats/trades) |
| Lado del agresor | `side`: «The side that initiates the trade. Can be **A**sk for a sell aggressor in a trade, **B**id for a buy aggressor in a trade, or **N**one where no side is specified.» | [Trades](https://databento.com/docs/schemas-and-data-formats/trades) |
| Hora | `ts_event`: hora de recepción en el motor de la bolsa, en nanosegundos desde 1970 (UTC). También `ts_recv` y `sequence` de la bolsa | [Trades](https://databento.com/docs/schemas-and-data-formats/trades) |
| `tbbo` | Cada trade **con el mejor bid y ask justo antes** del trade. Subconjunto de MBP-1. Sirve para ver si el trade se comió el nivel y cuánto había en el libro | [TBBO](https://databento.com/docs/schemas/tbbo), [MBP-1 vs. TBBO](https://databento.com/docs/faqs/difference-between-mbp-and-tbbo) |
| Trades sin lado en CME | «Implied trades may not have an aggressing side set. These trades will be normalized with side set to **N**one.» | [GLBX.MDP3](https://databento.com/docs/datasets/glbx-mdp3) |
| Eurex | Las operaciones fuera de libro (TES) vienen con `publisher_id` `XEUR.EOBI.XOFF`; las del libro, con `XEUR.EOBI.XEUR`. Se guardan solo las del libro, como en ADR 0011 | [XEUR.EOBI](https://databento.com/docs/datasets/xeur-eobi) |
| Historia | CME desde junio de 2010; Eurex desde el 2025-03-10 (medido en ADR 0011) | ADR 0011 |
| Cobro | El histórico se cobra por uso, por tamaño sin comprimir. «There is no monthly subscription fee for usage-based historical data.» | [FAQ de uso y créditos](https://databento.com/docs/faqs/usage-pricing-and-data-credits) |
| Crédito gratis | «All new users receive $125 in free credits upon signup.» Vence a los **6 meses** | [FAQ de uso y créditos](https://databento.com/docs/faqs/usage-pricing-and-data-credits) |
| El pago por uso sigue | «Usage-based historical data is not being removed» (16-04-2025, cuando lanzaron el plan Standard de USD 179/mes, que es para datos **en vivo**) | [Blog de Databento](https://databento.com/blog/introducing-new-cme-pricing-plans) |
| Precio por GB de `trades` | **No publicado** en las páginas leídas (`/pricing` no se puede leer sin JavaScript). En ADR 0011 se midió ~USD 65/GB para `ohlcv-1m` de CME; no se sabe si `trades` cuesta lo mismo por GB | — |
| Licencia del histórico para uso personal | **No encontrada.** La página de licencias habla solo de datos **en vivo**: allí «Personal» es uso «solely for a non-professional individual's own investment decisions, research, or educational purposes», y para CME en vivo el uso personal está «Included with Standard plan (up to 2 devices)». También avisa: «some venues don't automatically consider API use as a non-display use case» | [Plans and live data](https://databento.com/docs/portal/live-data) |

**Crédito que queda.** Según `docs/analysis/2026-11-programa-3-borrador.md`, las cargas ya hechas gastaron **USD 100,96** de los 125, así que quedan unos **USD 24**. El saldo real solo se ve en el portal de Databento. El crédito vence a los 6 meses del alta (la cuenta se usó por primera vez el 23-11-2026; la fecha exacta del alta está en el portal). El programa 3 también quiere usar Databento (decisión 4 de ese borrador), así que **los dos pedidos compiten por el mismo saldo**.

**Costo.** No damos una cifra porque no la medimos: medirla exige llamar a la API, y en esta tarea no se llamó a ninguna. El importador de ADR 0011 ya tiene `--estimate`, que usa solo `metadata.get_cost` y `get_billable_size` («Access to metadata ... is free», [Basics](https://databento.com/docs/api-reference-historical/basics)). Con eso, el dueño ve el costo exacto de, por ejemplo, una semana de `ES.c.0` en `trades` y en `tbbo` antes de gastar un centavo. El costo crece con el número de trades, no con el tiempo: un día de mucho movimiento cuesta más que uno tranquilo.

**Esfuerzo.** Bajo. El SDK, la key, el tope de gasto (`max_usd`) y el `--estimate` ya existen (`config/databento.toml`, `intelligence/`). Falta: el esquema nuevo en el importador, una tabla nueva de solo agregar (migración), su contrato en `contracts/` y el detector en Rust (#916).

## B. IBKR: histórico de ticks (`reqHistoricalTicks`)

La documentación nueva de IBKR está en `interactivebrokers.com/docs/tws-api/` (la de GitHub dice «This documentation is now deprecated»).

| Punto | Dato | Fuente (leída el 30-11-2026) |
|---|---|---|
| Qué es | «Historical Time & Sales will return the same data as what is available in Trader Workstation under the Time and Sales window.» | [Historical Time & Sales](https://interactivebrokers.com/docs/tws-api/doc/md/historical-ticks.md) |
| Tope por pedido | «Number of distinct data points. Max is 1000 per request.» | ídem |
| Historia | «Historical tick data is only available for the last 3 years.» | ídem |
| Sesiones | «Data will not be returned from multiple trading sessions in a single request; Multiple requests must be used.» | ídem |
| Suscripción | «Time & Sales data requires a Level 1, Top Of Book market data subscription.» | ídem |
| Campos de cada trade (`HistoricalTickLast`) | `time` («The UNIX timestamp»), `price`, `size`, `exchange`, `specialConditions`, y `tickAttribLast` (`pastLimit`, `unreported`). **No hay campo de lado del agresor** | [HistoricalTickLast](https://interactivebrokers.com/docs/tws-api/ref/historical-tick-last.md), [TickAttribLast](https://interactivebrokers.com/docs/tws-api/ref/tick-attrib-last.md) |
| Resolución de la hora | La documentación no la dice. Hay que verla en una prueba | — |
| Ritmo (pacing) | Pedidos en general: «Maximum Market Data Lines divided by 2, per second»; con las 100 líneas por defecto, 50 por segundo. Para barras de 30 s o menos: no repetir un pedido idéntico en 15 s, no más de 6 pedidos del mismo contrato en 2 s, y «Making more than 60 requests within any ten minute period». **No dice** si esta última regla vale para `reqHistoricalTicks` | [Pacing Limitations](https://interactivebrokers.com/docs/tws-api/doc/pacing-limitations.md), [Market Data Limitations](https://interactivebrokers.com/docs/tws-api/doc/md/market-data-limitations.md) |
| Filtrado | «Historical data is filtered for trade types that occur away from the NBBO, such as combo legs, block trades, and derivative trades.» Para la absorción importa: los trades en bloque podrían no estar | [Market Data Limitations](https://interactivebrokers.com/docs/tws-api/doc/md/market-data-limitations.md) |
| Futuros vencidos | No hay datos de «Expired futures data older than two years counting from the future's expiration date» | ídem |

Si la regla de 60 pedidos cada 10 minutos se aplicara a los ticks, el tope sería de unos 60.000 trades cada 10 minutos (60 × 1.000). Cuántos trades tiene un día de ES no lo verificamos, así que no calculamos cuántos días se pueden bajar por hora.

**Lado del agresor.** IBKR no lo da. Se puede inferir comparando cada trade con el bid y el ask del momento (pedido aparte con `BID_ASK`, que «is counted twice» en el ritmo) o con la regla del tick (sube o baja respecto del trade anterior). Las dos son aproximaciones con error conocido, sobre todo cuando bid y ask cambian dentro del mismo segundo. Para la lección se tendría que decir que el lado es **estimado**.

## C. IBKR: tick by tick en vivo (`reqTickByTickData`)

| Punto | Dato | Fuente (leída el 30-11-2026) |
|---|---|---|
| Tipos | «`BidAsk`, `Last`, `AllLast`, `MidPoint`». `AllLast` suma «combos, derivatives, and average price trades which are not included in `Last`» | [Tick-By-Tick Data](https://interactivebrokers.com/docs/tws-api/doc/md/live-ticks.md) |
| Suscripción | «Time & Sales data requires a Level 1, Top Of Book market data subscription.» Además: «Unless requesting Delayed Watchlist Data, a paid data subscription is required to receive market data through the API» | ídem y [Market Data Limitations](https://interactivebrokers.com/docs/tws-api/doc/md/market-data-limitations.md) |
| Cuántas a la vez | «The maximum number of simultaneous tick-by-tick subscriptions allowed for a user is 5% of the user's total market data lines.» Con 100 líneas: **5** | ídem y [Specialized Market Data Lines](https://interactivebrokers.com/docs/general/market-data-subscriptions/market-data-lines/specialized-market-data-lines.md) |
| Ritmo | «No more than 1 tick-by-tick request can be made for the same instrument within 15 seconds.» | [Tick-By-Tick Data](https://interactivebrokers.com/docs/tws-api/doc/md/live-ticks.md) |
| Campos | `tickByTickAllLast(reqId, tickType, time, price, size, tickAttribLast, exchange, specialConditions)`. **Sin lado del agresor** | ídem |

Con 5 suscripciones: `AllLast` + `BidAsk` de ES y de NQ ocupan 4; queda una para YM (solo `AllLast`) o para FDAX. No alcanza para los cuatro con el lado estimado por bid/ask.

**Historia:** solo desde que se empieza a grabar. Para la lección sirve a mediano plazo (días o semanas grabadas); no da años.

## Requisitos de IBKR que valen para B y C

| Punto | Dato | Fuente (leída el 30-11-2026) |
|---|---|---|
| Precio CME no profesional | «CME Real-Time (L1)»: **USD 1,55/mes** no profesional; para profesional, «N/A». Nota 14: «Fee is waived if commissions generated are greater than USD 20.00». «CME Real-Time (L2)»: USD 12,10/mes | [Market Data Pricing](https://www.interactivebrokers.com/en/pricing/market-data-pricing.php) |
| Permiso de futuros | Nota 3: «Access to US Futures data requires clients to have US Futures Trading Permissions.» En la tabla, la nota 3 aparece en las filas L2 y L1+L2 de CME, **pero no en la fila «CME Real-Time (L1)»**. IBKR le **negó** al dueño el permiso de futuros (ADR 0017, 25-11-2026), así que no se sabe si puede contratar la L1. Se ve en el gestor de suscripciones | ídem |
| Eurex (FDAX) | «Eurex Core (L1)»: «Fee Waived» para no profesional. Nota: «Level I does not provide any market depth (just bid /ask).» | ídem |
| Saldo mínimo | «Clients should have $500 USD in their account in addition to the cost of all market data subscriptions.» También: «Must use an IBKR PRO account type», «Demo accounts cannot subscribe to data», y hay que habilitar el acceso a datos por API en el portal | [Market Data Requirements](https://interactivebrokers.com/docs/general/market-data-subscriptions/market-data-requirements.md), [Minimum Equity](https://interactivebrokers.com/docs/general/market-data-subscriptions/market-data-subscription-minimum-equity-balance-requirements.md) |
| Cobro | «Market data subscriptions are paid once, every calendar month» y «are **not** pro-rated» | [Market Data Costs and Fees](https://interactivebrokers.com/docs/general/market-data-subscriptions/market-data-costs-and-fees.md) |
| Datos en TWS frente a la API | «IBKR allows for free on-platform data; however, data on the API is considered off-platform.» Un dato gratis en la pantalla de TWS puede no llegar por la API | [TWS Data vs API Data](https://interactivebrokers.com/docs/general/market-data-subscriptions/tws-data-vs-api-data.md) |
| Cuenta paper | «Each Live user can share data with one (1) Paper account» | [Market Data Sharing](https://interactivebrokers.com/docs/general/market-data-subscriptions/market-data-users/market-data-sharing.md) |
| Guardar los datos | **No leído.** El acuerdo de suscriptor se muestra y se acepta en el portal al contratar; no se aceptaron términos en esta tarea | — |

La prueba de #530 (ADR 0017) trajo velas de 1 h de MNQ y MES sin suscripción de CME. Eso **no** prueba que los ticks funcionen sin ella: la documentación pide la L1 para Time & Sales.

Si el saldo de la cuenta no llega a USD 500, la opción IBKR implica un depósito. Esa es una decisión de dinero del dueño (ADR 0017 ya dice que la suscripción y el depósito van «solo con el OK del dueño»). No se leyó el saldo de la cuenta.

## Licencia de CME: uso sin pantalla (non-display)

Lo que se pudo leer, **sin verificar en el documento completo** (las páginas y los PDF de `cmegroup.com` no respondieron a la lectura automática el 30-11-2026):

- En los buscadores, el documento de políticas de licencias de CME aparece con la frase «All Non-Display Use must be licensed directly with CME Group», y menciona los sistemas de trading semiautomáticos.
- Databento define *non-display* como datos procesados por un programa sin mostrarlos, e incluye «algorithmic trading» e «internal analytics».

Un detector que corre en el motor sobre datos de CME **podría** contar como uso sin pantalla. Si se usa en vivo para decidir operaciones, eso es casi seguro; si se usa sobre histórico para estudiar y mostrar ejemplos en la academia, no lo sabemos. **No lo resolvemos acá:** queda como pregunta para el dueño, para leer el acuerdo que se acepte (Databento o IBKR) o para preguntar a CME. Mientras tanto, los datos se usan solo en la máquina del dueño, para estudio, y nunca se publican ni se suben al repo.

## D. Fuentes gratis buscadas

| Fuente | Qué se encontró | Veredicto |
|---|---|---|
| **CME DataMine** (Time & Sales desde 1982) | Es un producto pago, con pedido por API y precio según los datos pedidos. Hay una variante «for Education» y, según el buscador, muestras por dataset y «limited free historical data» en un FTP. Las páginas de `cmegroup.com` no se pudieron leer (tiempo agotado), así que no sabemos si las muestras traen tamaño y lado ni qué licencia tienen | Sin verificar. No se baja nada sin leer la licencia |
| **CME DataMine for Education** | Por el nombre, es para instituciones académicas. No se pudo leer | Probablemente no aplica a un usuario particular. Sin verificar |
| **Eurex / Deutsche Börse** | Venden datos históricos (A7 y la tienda de datos). No se encontró una muestra gratis de trades de FDAX con licencia de uso | ❌ |
| **Datasets académicos o de Kaggle** | Los que circulan suelen ser datos de proveedores sin licencia clara para redistribuir | ❌ por licencia |
| **Rithmic o CQG vía broker** | Se contratan con un broker de futuros y piden cuenta. No se investigaron más: abrir una cuenta está fuera de esta tarea, y el pedido era solo si eran gratis | No investigado a fondo |

## Conclusión

1. **No hay una fuente 100 % gratis** con trades uno por uno, lado del agresor y licencia clara para ES, NQ, YM y FDAX.
2. La opción **ya paga** que mejor encaja es el **crédito gratis de Databento** que queda: trae el lado del agresor de la bolsa, nanosegundos, CME desde 2010 y Eurex desde 2025-03, y el importador ya existe. El límite es el saldo (unos USD 24) y que compite con el programa 3.
3. IBKR es barato (USD 1,55/mes la L1 de CME, Eurex L1 sin cargo), pero **no da el lado del agresor**, tiene 3 años de historia, bajarla es lento, y la cuenta puede no cumplir los requisitos (permiso de futuros negado, saldo mínimo de USD 500 no verificado).
4. En los dos casos falta leer los términos de licencia para uso personal sin pantalla.

## Medición: una semana de ES (01-12-2026, #1082)

Decisión del dueño: «Medir costo y probar 1 semana de ES (tope USD 10)». Herramienta: `python -m cfds_intel.databento.ticks` (`config/databento_ticks.toml`). Pedido: `ES.c.0`, GLBX.MDP3, 2024-03-18 → 2024-03-23 (exclusivo), antes del fuera de muestra (2025-11-01).

| Esquema | `get_cost` antes de bajar | Resultado | Archivo (fuera del repo) |
|---|---|---|---|
| `trades` | USD 2,0516 | **bajado** (01-12-2026 15:19 UTC) | 27,2 MB `.dbn.zst` (≈ 78,7 MB sin comprimir) |
| `tbbo` | USD 3,4193 | **rechazado por Databento**: `402 account_insufficient_funds`. No se cobró ni quedó archivo | — |

- **Gastado con esta herramienta: USD 2,05** (el `get_cost` del pedido; el cobro final se ve en el portal). Tope: USD 10.
- **El crédito del portal no alcanzó para `tbbo` (USD 3,42)** después de `trades`: el saldo real es menor que los ~USD 24 que se suponían. Hay que mirarlo en el portal antes de pedir más.
- **Chequeo descriptivo** (sin hipótesis, sin fila en el registro de resultados): un solo contrato en toda la semana (ya pasó el vencimiento de marzo), un solo publisher, todos los registros son trades, `ts_recv` creciente, todos los precios en la grilla de 0,25, sin tamaños en cero. El lado del agresor viene en prácticamente todos (4 trades sin lado en la semana, ninguno en la sesión regular). En la sesión regular del 20-03-2024 (13:30–20:00 UTC) el footprint tiene unos 230 niveles de precio, casi todos con volumen de los dos lados. **Sirve para el footprint y la absorción**; falta `tbbo` para ver el libro antes del trade.
- La licencia para uso personal sigue sin leer (decisión 4 de ADR 0023): el dato no se publica ni se comparte, y ninguna orden se decide con él.
