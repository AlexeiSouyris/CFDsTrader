# 0028 – Probabilidades implícitas de mercados de predicción (Kalshi y Polymarket)

- **Estado:** propuesta — pendiente de aprobación del dueño
- **Fecha:** 2026-12-01
- **Aprobada por:** (pendiente; el dueño, en modo de un solo constructor, `CLAUDE.md`). **Nada de este ADR habilita dinero real ni órdenes reales; tampoco operar en estos mercados.**
- **Issue:** #1127 (épica #1031, «Mercado de predicción»). Código, apagado hasta la aprobación: #1129 (ingesta), #1130 (gateway), #1131 (panel).
- **Relacionados:** [ADR 0012](0012-tesoro-y-vix.md) (curva del Tesoro, con la que se compara), [ADR 0003](0003-modelo-adaptativo-y-contexto.md) §C (el contexto se mide antes de sumar al puntaje), `docs/analysis/2026-11-autoanalisis.md` (Kalshi y Polymarket bloqueados en España).

## Contexto

El dueño eligió el 01-12-2026 «Mercado de predicción» (épica #1031): mostrar las probabilidades que implican los precios de Kalshi y Polymarket para la **próxima decisión de la Fed** y para **eventos geopolíticos**, al lado de nuestra curva del Tesoro. Es **informativo**: no es asesoramiento ni una señal.

Es una **fuente nueva** (`CLAUDE.md` §6): necesita este ADR aprobado antes de que la ingesta haga un solo pedido.

### Lo que se comprobó el 01-12-2026 (~17:55 UTC, `curl` con `User-Agent: cfds-intel/0.1 (automated data reader)`, sin clave, siete pedidos, desde el Mac mini)

#### Kalshi

| Punto | Dato |
|---|---|
| Documentación | [Quick start: market data](https://docs.kalshi.com/getting_started/quick_start_market_data): «No authentication headers are required» para los datos de mercado. Base `https://external-api.kalshi.com/trade-api/v2` (también `https://api.elections.kalshi.com/trade-api/v2`) |
| Endpoints | `GET /events?series_ticker=KXFED&status=open`, `GET /markets?series_ticker=KXFED&status=open&limit=…&cursor=…`, `GET /series/KXFED` ([Get Markets](https://docs.kalshi.com/api-reference/market/get-markets): `limit` hasta 1000, paginado con `cursor`) |
| Respuesta real | `200 application/json`. Eventos `KXFED-26DEC` («Fed funds rate after Dec 2026 meeting?», 09-12-2026), `KXFED-27JAN`, … Mercados binarios «Above X%» (`strike_type: "greater"`, `floor_strike`), por ejemplo `KXFED-27APR-T4.50` |
| Regla | `rules_primary`: resuelve «Yes» si el **límite superior** de la tasa objetivo publicado por la Fed es **mayor** que X % después de la reunión |
| Campos de precio | `yes_bid_dollars`, `yes_ask_dollars`, `last_price_dollars` (texto, en dólares de 0 a 1), `volume_fp`, `open_interest_fp`, `close_time`, `updated_time`, `status` |
| Frescura | La documentación avisa que `/markets` está en caché y «can lag the exchange by several seconds». No publica límites de pedidos |
| Términos | Usar la API implica aceptar el [Kalshi Developer Agreement](https://kalshi-public-docs.s3.amazonaws.com/Kalshi-Developer-Agreement.pdf); no se leyó la cláusula de redistribución de datos. **La revisión es del dueño.** |

#### Polymarket

| Punto | Dato |
|---|---|
| Documentación | [Discover markets](https://docs.polymarket.com/market-data/discover-markets.md): Gamma API, base `https://gamma-api.polymarket.com`, «This data is public and does not require authentication» |
| Endpoints | `GET /tags/slug/{slug}` (id de la etiqueta), `GET /events/keyset?closed=false&limit=…&tag_id=…&after_cursor=…` (eventos abiertos con sus mercados) |
| Respuesta real | `fed-rates` = id `100196`, `geopolitics` = id `100265`. Eventos como «Fed decision in December», «How many Fed rate cuts in 2026?» |
| Campos de precio | Por mercado: `question`, `groupItemTitle`, `outcomes` y `outcomePrices` (**texto con JSON adentro**, por ejemplo `"[\"Yes\", \"No\"]"`), `bestBid`, `bestAsk`, `lastTradePrice`, `volumeNum`, `liquidityNum`, `endDate`, `closed`, `active`, `updatedAt` |
| Límites | La documentación leída no los publica |
| Términos | Términos de uso de polymarket.com (no se leyeron) y la página de restricciones geográficas (`docs.polymarket.com/api-reference/geoblock`), que habla de operar. **La revisión es del dueño.** |

**Ojo:** Kalshi y Polymarket están **bloqueados en España** (autoanálisis de 11-2026). Leer datos públicos no es operar, pero lo decide el dueño.

## Decisión (propuesta)

1. **Solo lectura de datos públicos, sin clave y sin cuenta.** Nunca se crea cuenta, nunca se opera ni se envía una orden a estos mercados.
2. **Qué se lee** (`config/prediction_markets.toml`):
   - Kalshi: los mercados abiertos de las series de `[kalshi] series` (propuesta: `KXFED`).
   - Polymarket: los eventos abiertos de las etiquetas de `[polymarket] tag_slugs` (propuesta: `fed-rates`, `geopolitics`), con un tope de eventos y de mercados por corrida.
3. **Qué se guarda:** una foto por corrida, en una tabla de **solo agregar** (`prediction_market_quotes`): mercado, evento, pregunta, regla de strike (Kalshi), cierre, `yes_bid`, `yes_ask`, `last_price` (decimales exactos, de 0 a 1), volumen e interés abierto. Retención configurable (propuesta: 400 días).
4. **Hora (§5b):** cada foto vale desde **nuestra hora de lectura** (`retrieved_at`). Nunca se rellena el pasado.
5. **Probabilidad implícita** (la calcula el gateway, en Rust, con `rust_decimal`): punto medio de `yes_bid` y `yes_ask` si el diferencial es ≤ `[fed] max_spread`; si no, el último precio; si tampoco hay, «sin precio». Para la Fed: P(límite superior > X) por strike y, por diferencia entre strikes vecinos, la probabilidad de cada rango, más la tasa esperada. **No es una probabilidad «real»**: lleva comisiones, prima de riesgo y poca liquidez; se dice en la UI.
6. **Comparación con nuestra curva:** al lado, los rendimientos del Tesoro (1M, 3M, 6M, 1Y, 2Y) de `treasury_yields` disponibles a la hora del pedido. Solo se muestran juntos; no se mezclan en un número.
7. **Ritmo:** cada hora (cron), pocas decenas de pedidos por corrida, con pausa entre pedidos.
8. **Apagado hasta la aprobación:** `[kalshi] enabled = false` y `[polymarket] enabled = false`. Apagado, el comando dice «apagado» y sale con 0 sin abrir ninguna conexión.
9. **Solo contexto, rotulado «informativo, no es asesoramiento»:** no entra en señales ni estrategias sin el proceso de hipótesis (ADR 0003 §C).

### Qué tiene que decidir el dueño

- **A. Aprobar las dos** fuentes.
- **B. Aprobar solo Kalshi** (regulada por la CFTC en EE. UU., datos de la Fed más ordenados).
- **C. Aprobar solo Polymarket** (más eventos geopolíticos).
- **D. Ninguna** (por los términos o por el bloqueo en España): el código queda apagado.

## Alternativas consideradas

- **CME FedWatch:** la referencia de probabilidades de la Fed, pero sale de futuros de fondos federales (datos pagos o con términos más estrictos). Preferencia del dueño: gratis primero.
- **Calcular la probabilidad desde nuestra curva del Tesoro:** posible más adelante, pero mezcla prima por plazo y no da eventos geopolíticos.
- **Sitios agregadores de terceros:** números de otro, sin hora ni detalle auditables.

## Consecuencias

- Una tabla nueva de solo agregar y unos cientos de filas por hora cuando se encienda.
- El panel muestra «sin datos» hasta la primera lectura.
- Riesgos: mercados poco líquidos (diferencial grande), reglas de resolución distintas entre plataformas, cambios sin aviso en la API (Polymarket ya tiene `v1` y `v2`), términos y bloqueo geográfico. Si una respuesta no tiene la forma esperada, la corrida falla sin guardar a medias.
