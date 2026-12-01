# 0026 – Cadena de opciones SPX de Cboe para niveles GEX

- **Estado:** aprobada — opción B (carga manual), 01-12-2026
- **Fecha:** 2026-12-01
- **Aprobada por:** el dueño (Alexei), 01-12-2026, en modo de un solo constructor (`CLAUDE.md`). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #1084. Código: #1085 (ingesta y cálculo), #1086 (gateway y panel).
- **Relacionados:** [ADR 0012](0012-tesoro-y-vix.md) §2 (VIX de Cboe: términos y decisión del dueño), lección 11.3 de la Academia (GEX).

## Contexto

El dueño eligió el 01-12-2026 «Niveles GEX reales»: calcular la exposición gamma (GEX) del SPX por strike con datos gratis y diferidos de Cboe, y llevar los niveles a ES y a US500 con la base (precio propio − SPX), marcada como estimación. Hoy la lección 11.3 explica el GEX sin datos reales.

Es una **fuente nueva** (`CLAUDE.md` §6): necesita este ADR aprobado antes de hacer un solo pedido.

### Lo que se comprobó el 01-12-2026 (desde el Mac mini, ~15:16 UTC)

| Punto | Dato |
|---|---|
| URL | `https://cdn.cboe.com/api/global/delayed_quotes/options/_SPX.json`. Responde `307` y redirige a `https://cdn-api.cboe.com/api/global/delayed_quotes/options/_SPX.json` |
| Prueba | Un `GET` con `User-Agent: cfds-intel/0.1 (automated data reader)` (el mismo que usa el VIX): **`403` con la página «Attention Required! \| Cloudflare»**. Con `Accept: application/json`, igual. Un lector web genérico, también `403`. El CSV del VIX (`VIX_History.csv`), en el mismo minuto y con el mismo `User-Agent`: `200 text/csv` |
| Campos | **No se pudieron verificar.** No hay documentación oficial del JSON. Un listado de terceros (no oficial) dice que trae precio, IV, griegas, volumen e interés abierto por contrato; no se toma como dato. Por eso la config deja vacío el mapa de campos: se llena cuando se vea una respuesta real |
| Hora | Los datos son **diferidos** (página «Delayed Quotes»). Se guarda `retrieved_at`; los niveles valen solo desde esa hora (§5b) |
| Términos | Los de cboe.com ya resumidos en el ADR 0012 §2: uso personal no comercial; sin consentimiento escrito prohíben guardar en un sistema de recuperación electrónica. **La revisión de términos es del dueño.** |

**No se esquivó nada** (ni cambio de `User-Agent` a uno de navegador, ni cookies, ni proxys): un desafío anti-bots se respeta (ADR 0012 §2.3). Mientras Cloudflare responda `403` al lector automático, la ingesta automática **no puede funcionar**.

## Decisión

1. **Construir todo el camino sin depender de la fuente**, apagado: contrato, tabla de solo agregar con la cadena cruda (`strike`, vencimiento, tipo, interés abierto, IV y gamma si viene), cálculo del GEX, endpoint y panel. Interruptor `[source] enabled = false` en `config/gex.toml`; apagado no se hace **ningún** pedido.
2. **Cálculo** (convención estándar): por contrato `OI × Γ × 100 × S² × 0,01` (dólares por 1 % de movimiento del SPX), **positivo en calls y negativo en puts**. Si la fuente no trae gamma, Black-Scholes con la IV del contrato, tasa y dividendos de config. Dólares con `Decimal`. Resultados: GEX por strike, signo total (**régimen positivo / negativo**), nivel *zero-gamma* (donde el perfil de GEX cambia de signo moviendo el spot), *call wall* (strike con más GEX de calls), *put wall* (strike con más GEX negativo de puts) y los N strikes de mayor |GEX|.
3. **Supuesto de posición de los dealers, con incertidumbre explícita:** la convención supone que los dealers están **comprados en calls y vendidos en puts** (los clientes venden calls cubiertas y compran puts de protección). El interés abierto no dice quién está de cada lado: si el supuesto falla, el signo del GEX puede estar al revés. La UI lo dice al lado del régimen.
4. **Base a ES / US500 = estimación:** `base = cierre propio − spot SPX`, con la vela de 15 m propia que cierra a la hora del spot (cierre de contado, 16:00 ET, porque la foto se toma antes de la apertura). Nivel en ES = nivel SPX + base. Se guarda la base con su hora; sin vela propia en tolerancia, no hay base (no se inventa).
5. **Una o dos fotos por día antes de la apertura de Nueva York**, horas UTC en config.
6. **Solo contexto descriptivo:** no entra en ninguna señal ni estrategia sin pasar antes por el proceso de hipótesis (ADR 0003 §C).

### Qué tiene que decidir el dueño

- **A. Aprobar Cboe** tal como está: el código queda listo, pero la ingesta automática se frena con `403` mientras Cloudflare lo bloquee. Con el permiso, se pide la autorización a Cboe (`permissions@cboe.com`, ADR 0012) o se espera a que el endpoint responda.
- **B. Aprobar Cboe con carga manual:** el dueño guarda el JSON desde su navegador (como cualquier visita a la página «Delayed Quotes») y la ingesta lo lee de un archivo (`--file`). Con el primer archivo se verifican y se fijan los campos.
- **C. Otra fuente** (por ejemplo, la cadena de opciones de IBKR por IB Gateway, que ya usamos): requiere verificar suscripción y costo de datos de opciones; sería otro ADR.

## Alternativas consideradas

- **Esquivar Cloudflare** (`User-Agent` de navegador, navegador sin cabeza, proxys): descartado. Va contra el ADR 0012 §2.3 y contra la regla de no esquivar controles anti-bots.
- **Sitios de terceros con GEX ya calculado:** son números de otro, sin el detalle por contrato ni la hora real de los datos; no se pueden auditar.
- **Datos pagos de Cboe (DataShop) u OPRA por un proveedor:** preferencia del dueño, pagar solo si hace falta. Queda como opción si A, B y C fallan.

## Consecuencias

- Dos tablas nuevas de solo agregar (`option_chain_quotes`, `gex_snapshots`) y, cuando se encienda, uno o dos pedidos por día.
- El panel muestra «sin datos» hasta que haya una foto real.
- Riesgos: supuesto de los dealers (signo), IV diferida, base medida a otra hora que el nivel (la base cambia poco, pero cambia), vencimientos 0DTE que pesan mucho y desaparecen en el día. Todo se muestra como estimación.

## Decisión del dueño

**Aprobada la opción B** el 01-12-2026. Respuesta textual del dueño, informada por su agente: «B: guardado manual (Recommended)».

Cómo queda (#1085):

- **Ningún pedido automático a Cboe.** `config/gex.toml`: `[source] enabled = true`, `mode = "file"`. El modo `fetch` queda en el código pero **no** está aprobado (403 de Cloudflare; no se esquiva nunca).
- El dueño guarda el JSON de la URL de este ADR **desde su navegador**, antes de la apertura de Nueva York, en una carpeta fuera del repo (`inbox_dir`, por defecto `~/cfds-data/cboe/inbox/`). `python -m cfds_intel.gex snapshot` (cron o launchd) toma el `*.json` más nuevo, lo guarda y lo mueve a `done_dir`; si no sirve, a `rejected_dir`.
- §5b: la foto vale desde `retrieved_at` = la más tardía entre la hora del archivo y la de la ingesta. Un archivo guardado después de `[schedule] latest_local` (09:25 de Nueva York, día hábil) o con más de `max_file_age_minutes` se rechaza: el spot ya no sería el cierre de contado anterior.
- `[source.fields]` sigue vacío hasta el primer archivo real: con el mapa vacío, el comando imprime el inventario de campos (claves y tipos, sin valores) para llenarlo. Pasos en `docs/guides/gex-archivo-cboe.md`.
- La revisión de los términos de cboe.com (uso personal, ADR 0012 §2) sigue siendo del dueño.
