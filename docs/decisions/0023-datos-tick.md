# 0023 – Trades uno por uno (tick by tick) de futuros para la absorción

- **Estado:** propuesta
- **Fecha:** 2026-11-30
- **Aprobada por:** pendiente (el dueño; modo de un solo constructor, `CLAUDE.md`)
- **Issue:** #982 (lección 11.4; detector: #916; relacionados: ADR 0011 Databento, ADR 0017 IBKR, `docs/analysis/2026-11-programa-3-borrador.md` decisión 4)
- **Investigación:** [`docs/research/2026-11-datos-tick-absorcion.md`](../research/2026-11-datos-tick-absorcion.md), con todas las fuentes y citas, leídas el 30-11-2026

## Contexto

La lección 11.4 define la absorción con trades grandes: en 60 s, al menos 3 trades de 50 contratos o más al mismo precio (±1 tick), sin que el precio avance, y confirmación en los 5 minutos siguientes. Para medirlo hace falta **cada trade** con hora exacta, precio, tamaño y **lado del agresor**, en ES, NQ y YM, y si se puede en FDAX.

Hoy solo hay barras de 1 minuto de Databento (ADR 0011) y velas de IG sin volumen. El dueño pidió (30-11-2026, #982): «Investigá opciones gratis».

Lo que se encontró (detalle y citas en la investigación):

| Opción | Lado del agresor | Historia | Costo | Licencia para uso personal sin pantalla |
|---|---|---|---|---|
| A. Databento `trades` / `tbbo` | Sí (`side`, de la bolsa) | CME desde 2010, Eurex desde 2025-03-10 | Por uso, del crédito gratis que queda (~USD 24, a confirmar en el portal). Costo exacto: con `--estimate` (metadata gratis) | No encontrada |
| B. IBKR `reqHistoricalTicks` | No (se estima con bid/ask o regla del tick) | 3 años, 1.000 ticks por pedido | CME L1 no profesional USD 1,55/mes; Eurex L1 sin cargo; saldo mínimo USD 500; posible permiso de futuros (negado al dueño) | No leída |
| C. IBKR `reqTickByTickData` (grabar en vivo) | No (se estima con `BidAsk`) | Desde que se graba | Igual que B; 5 suscripciones a la vez con 100 líneas | No leída |
| D. Gratis (CME DataMine, Eurex, académicos) | — | — | No se encontró ninguna gratis con licencia clara | — |

## Decisión (propuesta)

1. **Fuente: Databento, esquema `tbbo`** (cada trade con su lado y el mejor bid y ask justo antes), **solo histórico**, con el SDK y el importador que ya existen (ADR 0011).
   - Por qué `tbbo` y no `trades`: trae lo mismo más el libro de arriba antes del trade, que sirve para ver si el trade grande se comió el nivel. Si `--estimate` muestra que cuesta mucho más que `trades`, se usa `trades`. Lo decide el dueño con las dos cifras.
2. **Una muestra chica, no años.** Primero **una semana de `ES.c.0`**. Con eso se prueba el detector (#916) y se arman los ejemplos de la lección. Después, si alcanza el crédito, NQ, YM y FDAX (FDAX solo en `XEUR.EOBI.XEUR`, sin las operaciones fuera de libro, como en ADR 0011).
3. **Costo antes que nada.** El importador corre `--estimate` (solo `metadata.get_cost` y `get_billable_size`, gratis) y **frena** si pasa el tope. El tope de esta carga lo fija el dueño (propuesta: **USD 10**, para dejar saldo al programa 3). Nada se baja sin el OK del dueño sobre la cifra medida.
4. **Guardado:** tabla nueva de solo agregar (migración nueva), con su contrato en `contracts/`, la hora en UTC, `ts_event` en nanosegundos, `instrument_id` del contrato real, `side`, precio y tamaño como decimales exactos. Solo en la base del Mac mini (`CFDS_DATA_MACHINE=1`), **nunca en el repo**. Los tests usan datos sintéticos.
5. **Cálculo:** el detector de absorción vive **solo en Rust** (#916), sobre esta tabla. Python solo baja y guarda.
6. **Uso:** estudio y academia, en la máquina del dueño. No se publica ni se comparte el dato crudo. Ninguna orden se decide con estos datos mientras no esté resuelta la licencia (punto 4 de las decisiones del dueño).
7. **IBKR queda como plan B** (B o C), solo si el dueño lo pide después de ver la muestra, y con su propia aprobación: suscripción, saldo y permisos son decisiones de dinero y de cuenta.

## Decisiones que tiene que tomar el dueño

1. **¿Se usa el crédito de Databento para esto?** Quedan ~USD 24 (USD 100,96 gastados según el borrador del programa 3; el saldo real está en el portal) y el programa 3 también lo quiere. Propuesta: tope de USD 10 para tick data.
2. **¿`tbbo` o `trades`?** Se decide con el costo medido de una semana de `ES.c.0` en cada esquema (`--estimate`, gratis).
3. **¿Qué ventana?** Propuesta: una semana reciente de ES, con al menos un día de noticia fuerte. Después, ¿NQ, YM y FDAX?
4. **Licencia:** leer en el portal de Databento qué permite el histórico de CME y Eurex para uso personal y sin pantalla (sigue abierta desde ADR 0011, pregunta 1), y citarlo acá antes de aceptar.
5. **IBKR (opcional, más adelante):** ¿se contrata CME Real-Time L1 (USD 1,55/mes, no prorrateado)? Antes hay que confirmar en el portal de IBKR que la cuenta cumple los requisitos: saldo de USD 500 o más, que se pueda contratar sin el permiso de futuros, y el acuerdo de suscriptor. Un depósito o una suscripción son gasto: solo con el OK explícito del dueño.

## Alternativas consideradas

- **IBKR `reqHistoricalTicks`:** barato y con 3 años de historia, pero **sin lado del agresor**: habría que estimarlo, y la lección mide justamente quién agrede. Además: 1.000 ticks por pedido, un ritmo que la documentación no deja claro para ticks, el filtrado de «block trades» en el histórico, y requisitos de cuenta sin verificar (permiso de futuros negado, saldo mínimo).
- **IBKR en vivo (`reqTickByTickData`):** no da historia, solo lo que se graba desde hoy; 5 suscripciones a la vez no alcanzan para los cuatro índices con bid/ask; tampoco trae el lado.
- **Databento `mbo`:** trae todo el libro, pero es mucho más pesado, y la absorción por trades grandes no lo necesita.
- **Comprar más crédito o el plan Standard de Databento (USD 179/mes):** el plan es para datos en vivo, y pagar no es necesario para una muestra. Va contra «pagar solo cuando haga falta».
- **CME DataMine y Eurex:** pagos. Las muestras gratis no se pudieron leer y su licencia no está verificada.
- **No hacer nada:** la lección 11.4 sigue con ejemplos sintéticos rotulados, y el criterio de los trades grandes sigue sin poder medirse.

## Consecuencias

- La lección 11.4 va a poder mostrar casos reales de trades grandes con el lado que da la bolsa, aunque sea en una ventana corta: los ejemplos no se pueden generalizar a otros períodos.
- Se agrega una tabla, una migración y un contrato. El importador de Databento suma un esquema.
- Se gasta crédito que también quiere el programa 3. Con el tope propuesto queda saldo para él.
- La licencia sigue siendo un riesgo abierto hasta que el dueño lea los términos (decisión 4).
- Ver la absorción en datos reales **no prueba que tenga ventaja**: cualquier prueba de una regla basada en esto sigue el registro de resultados y el presupuesto global (`CLAUDE.md` §5b).
