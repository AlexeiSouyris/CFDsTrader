# Programa 8: pre-registro (borrador). Fade de la desviación del VWAP con gamma positiva y absorción (ES 1m)

> **Estado: CERRADO sin congelar (01-12-2026).** Decisión del dueño del 01-12-2026 (tarjeta): «Correr solo el filtro (Recommended)». H8.1 y H8.2 **descartadas por el filtro de borde bruto** (§7.8: σ_h = 10,578 puntos; `E_bruto ÷ C` = 0,48, pide 2). No se congela nada, no se paga presupuesto (`W` sigue en 4,7500 %) y no se corre el conteo (punto 13). Issue #1108.
>
> Antes: **BORRADOR — no congelado, no vota, no gasta presupuesto hasta aprobación del dueño.** (Issue #1083)
>
> Escrito por un agente de IA (Claude Code) el 01-12-2026. Pedido del dueño del 01-12-2026: probar la estrategia «VWAP deviation fade» de un reel de Flowread. **No es una aprobación de congelar.** Cada hipótesis se congela por separado, con la aprobación explícita del dueño citada con sus palabras y la fecha (modo de un solo constructor, `CLAUDE.md`).
>
> **Mientras sea borrador no se corre nada** (salvo el filtro de borde bruto, autorizado el 01-12-2026 y anotado en §7.8): ni backtests, ni P/L, ni conteos, ni descargas. No hay `.sha256`, no hay fila en el libro del presupuesto global, no hay fila en `registro-de-resultados.csv` (no se corrió nada) y no hay secciones nuevas en `config/`. Todos los valores de este archivo son **propuestos**. Los que tiene que decidir el dueño están en §12.
>
> Para escribirlo **no se consultó la base de datos.** Las cifras de σ y de muestra son estimaciones gruesas a partir de números ya publicados en el repo (programa 7, filtro y conteo), no mediciones.

Nada de esto es una recomendación de operar.

## Resumen simple

**De dónde sale.** Un reel de Flowread describe un fade: en días de **gamma positiva de los dealers** (GEX del SPX > 0), cuando el precio llega a un **nivel de gamma** del SPX (llevado al ES) y además está en la **banda de 2σ o más del VWAP** de la sesión, se espera una **absorción** (mucho volumen agresivo sin avance) seguida de **agresión del otro lado**, y se entra contra el movimiento, con el stop detrás del extremo de la absorción y el objetivo en el VWAP. Lo que dice el reel no está verificado y no es evidencia.

**Qué se quiere saber:**

1. **H8.1 (sin absorción).** En días con GEX > 0, cuando una vela de 1 minuto del ES cierra en la banda de ±2σ del VWAP y toca un nivel de gamma, ¿el fade hasta el VWAP gana después de costos?
2. **H8.2 (con absorción).** Lo mismo, pero entrando solo si hubo absorción y agresión contraria, medidas con trades uno por uno (lado del agresor). ¿Gana después de costos y mejora a H8.1?
3. **H8.3 (descriptivo, sin voto).** El mismo fade en días de GEX < 0, sin régimen ni nivel, con otros k y tolerancias, y con costos de futuros.

**Lo honesto, antes que nada:**

- **Bloqueo 1, el más grande: no hay historia de GEX.** Los datos diferidos de Cboe solo dan la foto del momento, y además sus términos no permiten guardarlos sin permiso escrito (ADR 0012). Sin historia, H8.1 y H8.2 solo se pueden probar **hacia adelante**: juntando la foto de cada día desde que se congele la regla. Con la muestra esperada (§8), eso lleva **años**.
- **Bloqueo 2: H8.2 necesita trades con lado del agresor** (Databento `tbbo` o `trades`). El dueño **todavía no** dio el OK al costo ni a la descarga, y el ADR 0023 sigue en propuesta, con la licencia sin leer.
- **El filtro de borde bruto probablemente las descarte** (§7). Con los costos del CFD (1,10 puntos de ES ida y vuelta) e IC = 0,05, hace falta un σ de **44 puntos en el horizonte de la operación**. El ES se mueve unos **10 puntos en 1 hora** (estimado a partir del programa 7). El cociente esperado es ~0,5, cuando la regla pide 2.
- **Recomendación:** correr **primero** el filtro de borde bruto. Es gratis, usa velas de 1 minuto del ES que ya están guardadas y no mira ningún resultado de la regla. Si no pasa, el programa se cierra sin gastar presupuesto, crédito de Databento ni meses de recolección.

## 0. Pedido, alcance y relación con lo ya probado

- **Pedido del dueño** (Alexei), 01-12-2026: elegir esta estrategia del reel para probarla. Escribir el borrador no habilita correr ni gastar nada.
- **Instrumento:** **ES** (futuro del S&P 500, `GLBX.MDP3`, `ES.c.0`), que representa al **US500** (el CFD de IG). Es el único con nivel de gamma propio: los niveles salen de las opciones del SPX. NQ y YM quedan fuera, porque sus opciones (NDX, DJX) son otro mercado y no se pidieron.
- **Timeframe:** **1 minuto** (lo pide el reel). Solo velas cerradas.
- **Lo que ya se probó y se parece** (para no repetir sin saberlo):
  - **Hipótesis de gamma de Baltussen et al. (2021)** (momentum de la última media hora): R017 (pierde −2,0 % por mes con los costos del CFD) y R026 (antes de costos, en cero o negativa). Es el único efecto de gamma con buena evidencia académica según la lección 11.3, y en nuestros datos no pagó el spread.
  - **Toques de nivel sin flujo:** ronda 3 (números redondos, R020) y H5.1 (FVG, R035) no mostraron rebote. H5.1 incluso reaccionó un poco menos que el placebo.
  - **Absorción en un nivel con velas de 15 m** (H7.3): **0 operaciones** en 13 años. Mucho volumen y poco rango casi nunca van juntos en 15 m (programa 7, filtro y conteo §3).
  - **H7.1 y H7.2:** descartadas por el filtro de borde bruto (1,18 y 1,19 veces el costo; la regla pide 2). En 2 horas no hubo lugar para un borde de ese tamaño con los costos del CFD.
- **Lo nuevo acá:** (a) el **régimen de gamma** como condición, (b) la **banda σ del VWAP** como lugar, y (c) la absorción medida con **trades con lado** (no con velas). Las tres cosas faltan hoy en el motor o en los datos (§3).

## 1. Presupuesto de error (presupuesto global) y N

- **Regla:** la del presupuesto global (#660, adoptada en #690; `config/research.toml` `[alpha_budget]`; libro en `registro-de-resultados.md`, «Presupuesto global»). No hay un «5 % nuevo» para este programa.
- **Estado del libro al escribir esto (01-12-2026):** `W = 4,7500 %` (solo la fila de inicio de la época; el programa 7 se cerró sin congelar). Se vuelve a leer al congelar.
- **Apuesta que se pediría (pendiente de aprobación del dueño, no se asigna):** `α_j = mín(1,25 %, W/(1 + W))`, unilateral. Con `W = 4,75 %` es **1,25 %**, y paga `1,25/98,75 = 1,2658 %` al congelarse, pase o no, y aunque después no se corra.

| Si se congelan… | W antes | W después | Qué queda para todo el proyecto |
|---|---|---|---|
| Ninguna (descartadas por el filtro o sin muestra) | 4,7500 % | 4,7500 % | Todo |
| Una (H8.1 o H8.2) | 4,7500 % | 3,4842 % | ~3 hipótesis más |
| Las dos | 4,7500 % | 2,2184 % | ~2 |

- **Pedido:** **pendiente de aprobación del dueño.** Propuesta del agente: si pasa el filtro, **una sola** hipótesis vota (H8.1, la única con alguna chance de muestra, §8), y H8.2 queda **descriptiva** mientras no haya datos tick aprobados. Congelar paga aunque la recolección nunca llegue a la muestra mínima. Por eso **no conviene congelar antes** de que el conteo ciego (§8.3) muestre que la muestra llega en un plazo razonable.
- **N del Sharpe deflactado:** el que pida el CI al congelar (`tools/research/check_dsr_trials.py`: base 344 + filas de ML + hipótesis que votan). Es solo descriptivo.

## 2. Lo que viene de los programas anteriores sin cambios

- Estadística en `f64`; precios, P/L y costos en `Decimal`; horas en UTC (la sesión se define en America/New_York y se convierte).
- **Estrés de costos:** × 1,5 vota; × 2 solo se informa.
- **Sharpe deflactado** (`research::stats::deflated_sharpe`), umbral 0,95, solo descriptivo. **Test de suerte** con SplitMix64, semilla **20261125**, 1.000 repeticiones (solo reporte).
- **Sin look-ahead:** la decisión en la vela `t` usa solo lo disponible al **cierre** de `t` y se ejecuta en la apertura de `t + 1` (`CLAUDE.md` §5b).

## 3. Datos y definiciones (todo parametrizado; valores **propuestos**)

### 3.1 Sesión y velas

- **Velas:** ES de 1 minuto, `ohlcv-1m` de Databento (ADR 0011), ya guardadas desde 2011 en la base del Mac mini. Solo el contrato `c.0`. La vela de cada minuto va con su `contract_id`. **F1:** no se opera el día del roll (cuando cambia el `contract_id` de `c.0`).
- **Sesión:** horario de contado (RTH) **09:30–16:00 America/New_York**. El VWAP se ancla en la primera vela de las 09:30.
- **Calentamiento:** **ninguna señal antes de las 10:00 ET** (`warmup_minutes = 30`), porque σ con pocas velas es inestable.
- **Última entrada:** **15:00 ET** (`last_entry`). **Cierre forzado:** **15:55 ET** (`flat_at`). Nunca se pasa una noche (0 noches de financiación).

### 3.2 VWAP de la sesión y bandas σ (indicador nuevo, **solo en Rust**)

El motor **no calcula VWAP** hoy (#834). Si se congela, se agrega en `engine/` (crate de indicadores) con tests de no repintado. Python no lo recalcula.

Para cada vela cerrada `i` de la sesión, con `TP_i = (H_i + L_i + C_i)/3` y `V_i` el volumen real:

```
VWAP_t = Σ_{i≤t} TP_i · V_i / Σ_{i≤t} V_i
σ_t    = sqrt( Σ_{i≤t} V_i · (TP_i − VWAP_t)² / Σ_{i≤t} V_i )
banda superior k: VWAP_t + k · σ_t     banda inferior k: VWAP_t − k · σ_t
```

- **k = 2** (`band_k`) vota. k = 2,5 y k = 3 son descriptivos (H8.3).
- **Disparador en la banda:** la vela `t` **cierra** `≥ VWAP_t + k·σ_t` (lado corto) o `≤ VWAP_t − k·σ_t` (lado largo).
- Una vela con `V = 0` no cambia el VWAP. Si falta una vela (hueco de datos), la sesión sigue con las que hay. Si faltan más de **5 minutos seguidos** en la sesión, ese día no se opera (**F2**).

### 3.3 Régimen y niveles de gamma (indicador nuevo, **solo en Rust**)

**Supuesto de posición de los dealers (fijo, el estándar «ingenuo» de los GEX públicos):** los dealers están **largos en las calls y cortos en las puts** que tiene abiertas el público. Es un supuesto, no un dato. La lección 11.3 explica que con otro supuesto puede cambiar hasta el signo.

Con la foto diaria de la cadena de opciones del SPX (SPX y SPXW, vencimientos de **0 a 60 días**, `max_expiry_days = 60`), tomada **antes de la apertura** (interés abierto del cierre anterior, que publica la OCC), y `S` el precio del SPX:

```
GEX(S) = Σ_calls Γ_i(S) · OI_i · 100 · S² · 0,01  −  Σ_puts Γ_i(S) · OI_i · 100 · S² · 0,01
```

- **Γ_i** de Black-Scholes con la volatilidad implícita de cada opción (del precio medio de la foto). El forward de cada vencimiento sale de la paridad put-call en el strike más cercano al dinero, así que no hay que suponer dividendos. La tasa es la de referencia que ya usa el proyecto (SOFR, `config/`).
- **Régimen:** **GEX > 0** evaluado en `S` = el primer precio del SPX después de las 09:30 ET. Se fija **una vez por día** y no cambia en la sesión (**F3**: si falta la foto del día, ese día no se opera).
- **Niveles de gamma del día** (todos en puntos del SPX):
  1. `zero_gamma`: el `S` donde `GEX(S)` cambia de signo, buscado en una grilla de ±5 % alrededor del precio, con paso de 1 punto. Si hay más de uno, el más cercano al precio.
  2. `call_wall`: el strike con mayor `Γ·OI` de calls.
  3. `put_wall`: el strike con mayor `Γ·OI` de puts.
  4. Los **3 strikes** con mayor `|GEX neto por strike|`, sin repetir los anteriores.
- **Del SPX al ES:** `L_ES = L_SPX + base`, con `base = (precio del ES − SPX)` en el **primer minuto de las 09:30 ET** del día. La base queda fija en la sesión. El error es chico dentro del día y se informa como descriptivo.
- **«En un nivel»:** la vela `t` cumple `L_t − tol ≤ L_ES ≤ H_t + tol`, con **tol = 4 ticks = 1,00 punto de ES** (`level_tolerance_ticks = 4`). Para los cortos, el nivel tiene que estar del lado de la banda superior (`L_ES ≥ VWAP_t`); para los largos, del lado de la inferior. 8 ticks es descriptivo.
- **Aviso:** con strikes cada 5 puntos, «cerca de algún strike» se cumple casi siempre (lección 11.3). Por eso solo cuentan los **6 niveles como máximo** de arriba, no cualquier strike.

### 3.4 Absorción y agresión contraria (H8.2; necesita trades con lado)

Datos: trades de Databento con `side` (lado del agresor), esquema `tbbo` o `trades` (ADR 0023). Por vela de 1 minuto: `Vbuy_t` y `Vsell_t` = volumen de los trades con agresor comprador o vendedor, y `Δ_t = Vbuy_t − Vsell_t`.

Se **reusa sin cambios** `config/liquidity.toml` `[absorption]` (#1009) para las condiciones de volumen y rango, aplicado a velas de 1 minuto. La única diferencia es que el volumen pasa a ser el **agresivo del lado que empuja**:

1. **Mucho volumen agresivo del lado que empuja** (en la banda superior, compradores; en la inferior, vendedores): ese volumen de la vela `a` dividido por la mediana del mismo volumen en las `median_bars = 20` velas cerradas anteriores (sin la propia) da `≥ min_relative_volume = 2`.
2. **Poco avance:** `H_a − L_a ≤ max_range_atr = 0,5 × ATR(atr_period = 14)` de velas de 1 minuto.
3. **Agresión contraria:** en alguna de las `confirm_bars = 3` velas siguientes, una vela `c` con `Δ_c` del signo contrario al empuje y `|Δ_c| ≥ r × |Δ_a|`, con **r = 0,5** (`opposite_ratio`, **parámetro nuevo, a decidir**), **y** que cierre del otro lado del cierre de `a`.
4. La vela `a` es la vela disparadora de §3.2, o una de las **3 siguientes** (`absorption_window = 3`), y cumple «en un nivel» (§3.3).
5. La señal existe al **cierre** de `c`. Se entra en `c + 1`.

- **Alternativa (punto 9 de §12):** la definición de la lección 11.4: en 60 s, al menos 3 trades de 50 contratos o más al mismo precio (±1 tick), sin avance, y confirmación en los 5 minutos siguientes. Se usa una sola de las dos, fijada antes de congelar.
- **Descriptivo (H8.3):** la absorción con velas solamente (el detector `[absorption]` sobre `ohlcv-1m`, sin lado), que ya se puede calcular con los datos guardados.

### 3.5 Reglas de operación

| Elemento | H8.1 | H8.2 |
|---|---|---|
| Señal | Cierre de `t` en la banda k = 2 **y** en un nivel de gamma **y** GEX > 0 | Lo de H8.1, más absorción y agresión contraria (§3.4), confirmada en `c` |
| Entrada | Apertura de `t + 1`, contra el movimiento | Apertura de `c + 1` |
| Stop | Extremo de `t` (máximo si es corto, mínimo si es largo) **+ 2 ticks** (0,50 punto) | Extremo de las velas `a..c` + 2 ticks (detrás de la absorción) |
| Objetivo | `VWAP_t` al cierre de la vela de señal (**fijo**, no se mueve) | `VWAP_c` al cierre de la vela `c` (fijo) |
| Salida por tiempo | **60 velas** (`max_hold_bars = 60`) o 15:55 ET, lo que llegue primero | Igual |
| Stop mínimo y máximo | Si `|entrada − stop| < 0,5 × ATR(14)` o `> 3 × ATR(14)` de 1 m, no se opera (**F4**) | Igual |
| Objetivo del lado incorrecto | Si la entrada ya está del otro lado del objetivo (hueco), no se opera (**F5**) | Igual |
| Cuántas por sesión | La **primera** señal por lado y por sesión (**F6**) | Igual |

- **Stop y objetivo en la misma vela:** cuenta el **stop** (supuesto pesimista). Un **hueco a través del stop** se ejecuta a la apertura.
- **R** = resultado en puntos ÷ `|entrada − stop|`.
- Las reglas, F1 a F6 y el control son **funciones puras**, con tests: no repintado, roll, velas faltantes, hueco a través del stop, stop y objetivo en la misma vela, sesión corta.
- **Riesgo:** esto es investigación en backtest. Ninguna señal de este programa pasa al paper ni al riesgo sin un cambio de spec aparte (`CLAUDE.md` §5).

### 3.6 Costos (de `config/`, nunca en cero)

- **Escenario que vota: CFD de IG (US500)**, el vehículo del proyecto. Es la fórmula de la regla del presupuesto global §3.2: spread de `config/instruments.toml` (`spread_typical_points` de US500 = 0,9) y slippage de `config/backtest.toml` `[costs]`, sin comisión y con 0 noches. Da **C = 1,10 puntos ida y vuelta** (el mismo cálculo del programa 7 §3.6). Con × 1,5 son 1,65 (vota) y con × 2, 2,20 (se informa).
- Se aplica sobre los movimientos del **futuro**: el CFD sigue al futuro, y en 60 minutos la base casi no cambia.
- **Escenario de futuros** (sin voto, descriptivo): 1 tick de spread más el slippage de `[costs]` y la comisión de `config/futures_contracts.toml` (`[commission_ibkr_us]`), pasada a puntos. Lo calcula el código desde `config/`; no se escribe a mano acá.

## 4. H8.1: fade del VWAP 2σ en un nivel de gamma, con GEX > 0 (sin absorción)

- **Pregunta:** ¿el R neto medio por operación (costos del CFD) es > 0?
- **Candidata a votar** (pendiente del dueño, §1). Datos: velas de 1 m del ES (ya guardadas) **y** la foto diaria de GEX (no existe: §5).

## 5. H8.2: lo mismo con absorción y agresión contraria

- **Pregunta:** ¿el R neto medio por operación es > 0 **y** supera al de las señales de H8.1 que **no** tuvieron absorción?
- La mejora sobre H8.1 es un **criterio para pasar**, no una prueba aparte (no gasta α extra). Si el dueño quiere que la diferencia sea la prueba que vota, es otra definición, y se elige antes de congelar (punto 3 de §12).
- **Propuesta:** **descriptiva** mientras el ADR 0023 no esté aprobado y la muestra no alcance (§8).

## 6. Criterios para pasar (cada hipótesis que vota, todos) y descriptivos

1. **Significativa:** t unilateral de la media del R neto > 0, con error estándar de **Newey-West de 5 rezagos** sobre la serie diaria (el promedio de las operaciones de cada día; un día sin operaciones no entra). Tiene que dar p < `α_j` del libro al congelar.
2. **Estrés de costos:** la media sigue **> 0** con los costos × 1,5.
3. **Mitades:** media > 0 en la primera y en la segunda mitad cronológica de las operaciones.
4. **Lados:** media > 0 en los largos **y** en los cortos, o un solo lado con más del 70 % de las operaciones y media > 0 (se informa).
5. **Muestra mínima:** **100 operaciones** (el mínimo de los programas anteriores).
6. **H8.2, además:** media de H8.2 > media de las señales de H8.1 sin absorción, en el mismo período.

**Descriptivos (H8.3, sin voto, no gastan):** el mismo fade en días de **GEX < 0**; el fade **sin régimen ni nivel** sobre ES 1m 2013-02 → 2025-10, en las 51 ventanas de validación; k = 2,5 y 3; tolerancia de 8 ticks; costos de futuros y × 2; absorción con velas solamente; tasa de aciertos con IC de Wilson; R medio por tipo de salida; distancia media al objetivo en R; error de la base SPX→ES; Sharpe deflactado; test de suerte. Cualquier corrida descriptiva sobre datos (por ejemplo, el fade sin régimen en la historia) es una prueba: lleva su fila en el registro de resultados en el PR de su informe, y **pide el OK del dueño** antes de correrse (punto 13).

## 7. Paso previo: filtro de borde bruto (se corre **antes** de congelar, no gasta)

Regla del presupuesto global §3: `E_bruto ≥ k × C`, con `k = 2` (`edge_cost_factor`).

1. **Estimación previa.** No hay literatura con cita para esta regla exacta. El reel no es evidencia. Barbon y Buraschi (reversión con gamma positiva) es un documento de trabajo con una aproximación de la gamma, y no da un efecto por operación en este horizonte, así que no se puede convertir a puntos sin inventar. Vale entonces `E_bruto ≈ IC × σ_h` con **IC = 0,05** (`default_ic`, sin cita). **Ajustar el IC hasta que pase está prohibido** (regla §3.3).
2. **σ_h:** desvío estándar muestral del cambio del cierre del ES en **60 velas de 1 m** (el horizonte de §3.5), con la vela inicial y la final dentro de la misma sesión RTH y del mismo contrato, entre 2013-02-01 y antes del 2025-11-01. Es un dato descriptivo que **no usa la señal.** Lo calcula un agente **solo después** de que el dueño lo autorice (punto 12), con una conexión de solo lectura, y lo anota acá.
3. **C = 1,10** (§3.6, × 1).
4. **Umbral, solo con `config/`:** entra si `σ_h ≥ k × C ÷ IC = 40 × 1,10 =` **44 puntos de ES en 60 minutos.**
5. **Qué esperar (aviso, no es el filtro):** el programa 7 midió σ = 14,8 puntos en 2 horas para el ES (2013-02 → 2025-10). Escalado con √tiempo, eso da **~10,5 puntos en 1 hora**: σ_h ÷ umbral ≈ **0,24**, y `E_bruto ÷ C ≈ 0,05 × 10,5 ÷ 1,10 ≈` **0,48**, cuando la regla pide 2. Además, los días de gamma positiva suelen ser **menos** volátiles, así que el σ de esos días sería aún más bajo. **Lo esperable es que H8.1 y H8.2 queden descartadas por el filtro**, sin congelar ni pagar.
6. **Con costos de futuros** (descriptivo, no vota) tampoco alcanzaría: el costo baja a menos de 1 punto, pero el umbral sigue en decenas de puntos.
7. **No vale:** alargar el horizonte, cambiar el instrumento, condicionar σ_h a un subconjunto o cambiar los costos **después** de ver σ_h para que pase. Cambiar el vehículo del CFD a futuros es una decisión de spec aparte, no un ajuste de este programa.
8. **Resultado (01-12-2026, 16:42 UTC, #1108).** Corrido por un agente de IA (Claude Code) con la autorización del dueño del mismo día (tarjeta): «Correr solo el filtro (Recommended)». Solo el punto 12: **el conteo (punto 13) no se corrió**, no se miró ninguna señal (ni VWAP, ni bandas, ni niveles, ni régimen), no hay P/L y no se congeló nada.
   - **Datos:** `futures_bars_1m` (`source = 'databento'`, `GLBX.MDP3` `ES.c.0`, con `contract_id`), 4.413.419 velas de 1 m desde el 01-02-2013 hasta antes del 01-11-2025 (el fuera de muestra no se carga; el programa se frena si llega una vela posterior). Conexión con `default_transaction_read_only=on`. Sesión de contado XNYS 09:30–16:00 ET de `config/holidays/XNYS.toml` (con feriados y cierres tempranos): 3.153 sesiones.
   - **Código y comando:** el ejemplo `engine/crates/backtest/examples/programa_8_filtro.rs` (mismo enfoque que el σ_h del programa 7: ventanas superpuestas, una por vela, de 60 velas guardadas consecutivas de la sesión, con la inicial y la final del mismo contrato; `research::stats::std_dev`).

     ```text
     DATABASE_URL=...?options=-c%20default_transaction_read_only%3Don \
     cargo run --release -p cfds-backtest --example programa_8_filtro -- US500
     ```

   | | n | σ_h (puntos) | Umbral 40 × C | σ_h ÷ umbral | E_bruto = 0,05 × σ_h | E_bruto ÷ C (pide ≥ 2) | Con C × 1,5 = 1,65 |
   |---|---|---|---|---|---|---|---|
   | ES, 2013-02 → 2025-10 | 1.034.902 | **10,578** | 44,0 | 0,240 | 0,529 | **0,48** | **0,32** |
   | 2013-02 → 2020 (solo informa) | 641.992 | 7,058 | | | | 0,32 | |
   | 2021 → 2025-10 (solo informa) | 392.910 | 14,605 | | | | 0,66 | |

   - **No pasa.** El borde bruto esperado es **0,48 veces el costo** del CFD (0,32 con el estrés × 1,5), lejos de las 2 veces que pide la regla. Ni la mitad más volátil (2021–2025, 0,66) llega; elegir una mitad está prohibido igual (punto 7). Coincide con el aviso del punto 5 (~10,5 puntos y 0,48).
   - **Qué queda:** según §11.1, **H8.1 y H8.2 quedan «descartadas por el filtro»** y el programa se cierra sin congelar ni pagar (`W = 4,7500 %`, sin fila en el libro). No se compra nada (OPRA, `tbbo`) ni se arma la recolección de GEX. Una fila descriptiva en `registro-de-resultados.csv` (R042, «programa 8 (descriptivo)»: no vota ni suma al N del Sharpe deflactado).

## 8. Datos que hacen falta, bloqueos y tamaño de muestra

### 8.1 Datos

| Dato | Para qué | Estado |
|---|---|---|
| ES 1m `ohlcv-1m` (Databento) | VWAP, bandas, ATR, σ_h, descriptivos | **Guardado** desde 2011 (ADR 0011). Sin costo |
| Trades con lado del agresor (`tbbo` o `trades`, Databento) | Absorción de H8.2 | **Bloqueado.** ADR 0023 en **propuesta**. Crédito restante ~USD 24 según el ADR (el saldo real está en el portal), compartido con el programa 3. **El dueño no dio el OK** ni al costo (`--estimate`, gratis) ni a la descarga. La licencia de CME para uso personal sin pantalla **sigue sin leer**. Además, una prueba hacia adelante pide bajar trades **todos los días**: es un costo recurrente que hay que medir |
| Cadena de opciones del SPX (strikes, vencimientos, precios, interés abierto) | GEX, régimen y niveles | **No hay ninguno.** Ver §8.2 |
| Precio del SPX a las 09:30 ET | La base SPX→ES | Viene con la foto de la cadena |

### 8.2 El bloqueo de la historia de GEX (dicho sin vueltas)

- **Cboe diferido** (la página de cotizaciones con 15 minutos de demora) **solo da la foto del momento**: no hay historia que bajar. Y sus términos **no permiten guardar** los datos sin permiso escrito (ADR 0012; lección 11.3). El VIX se usa contra esos términos por una decisión explícita del dueño, solo para el VIX (`config/vix.toml`). Usar las opciones así sería **otra decisión del dueño**, y el agente no la recomienda sin leer los términos.
- **Historia paga** (candidatas **sin verificar**, no se leyó su documentación ni su precio): Cboe DataShop (opciones de fin de día), OptionMetrics, ORATS, series de GEX ya armadas por terceros (SpotGamma, SqueezeMetrics) y Databento **OPRA**. En OPRA, el costo de un período se puede medir **gratis** con `metadata.get_cost` sin bajar nada, pero hay que verificar en su documentación qué esquema trae el interés abierto. Las series de GEX de terceros usan **sus propios supuestos**: no serían la definición de §3.3. Cualquier proveedor nuevo lleva su **ADR** (`CLAUDE.md` §6).
- **Recolección hacia adelante (propuesta de diseño):**
  1. **Congelar la regla antes de juntar** (o al menos antes de mirar cualquier P/L). Todo lo que se junte después de congelar es una muestra **prospectiva** limpia.
  2. **Un trabajo diario en el Mac mini** (el `lab_worker` del cron), los días hábiles de NYSE: (a) a las **09:20 ET**, la cadena SPX/SPXW de 0 a 60 días con bid, ask e interés abierto; (b) a las **09:31 ET**, el primer precio del SPX y el del ES, para la base. Si una foto falla, se reintenta hasta las 09:45 ET. Si no llega, el día queda **sin régimen** (F3) y se anota.
  3. **Guardado:** tabla nueva de solo agregar (migración nueva), con su contrato en `contracts/`, horas en UTC, precios en decimales exactos. Solo en la base del Mac mini, **nunca en el repo**. Python solo baja y guarda. GEX, niveles y régimen se calculan **solo en Rust**.
  4. **Fuente:** a decidir por el dueño, con ADR. Opciones: (a) **IBKR** (ya hay IB Gateway; las opciones del SPX piden una suscripción de datos de OPRA, con costo y requisitos de cuenta **sin verificar**); (b) **Databento OPRA**, diario (si el costo medido es aceptable, también resuelve la **historia**, y es lo primero que conviene medir: gratis con `--estimate`); (c) Cboe diferido (bloqueado por los términos).
  5. **Ciego:** mientras se junta, solo se informan **cantidades** (días con foto, días con GEX > 0, señales por mes), nunca P/L. Es la misma regla del conteo previo de los programas 5 y 7.
- **Fuera de muestra:** los datos desde 2025-11-01 son fuera de muestra (`config/data_split.toml`, programas 5 y 7). La recolección hacia adelante cae entera ahí. Usarla para evaluar la regla congelada, **una sola vez** y al final, es exactamente el uso del fuera de muestra que pide la aprobación del dueño. Hasta entonces no se mira ningún resultado. Las velas de 1 m del ES posteriores al 01-11-2025 no se usan para nada antes de eso.

### 8.3 Tamaño de muestra (estimación gruesa, sin consultar datos)

Supuestos con un error de un factor 2 o 3: ~252 sesiones por año; GEX > 0 en el **50 % al 80 %** de los días (no medido: es el rango que suelen mostrar los gráficos públicos, sin cita verificada); un cierre en la banda de 2σ después de las 10:00 en el **30 % al 60 %** de las sesiones por lado; el toque de uno de los 6 niveles de gamma en el **10 % al 30 %** de esos casos; F4 a F6 sacan otro 20 %.

| Hipótesis | Operaciones por año (hacia adelante) | Años para 100 operaciones |
|---|---|---|
| H8.1 | **~5 a 70** | **~1,5 a 20** |
| H8.2 (absorción y agresión contraria, ~10 % a 30 % de H8.1) | **~1 a 20** | **~5 a 100** |

- **Conclusión:** sin historia de GEX, **H8.2 no es viable** como hipótesis que vota. H8.1 puede tardar años.
- **Antes de congelar:** si el dueño lo autoriza (punto 13), se **cuentan** las veces que el ES cierra en la banda de 2σ por sesión en 2013-02 → 2025-10, **sin régimen ni nivel** (el régimen no existe en la historia), solo cantidades y sin precios después de la señal. Eso afina la estimación de la banda. Si además se consigue la historia de GEX, se cuenta la regla completa.

## 9. Poder

Con `α = 1,25 %` unilateral (z ≈ 2,24), 80 % de poder (z ≈ 0,84) y un desvío de ~1,1 R por operación:

| Operaciones | Error estándar | R neto medio necesario |
|---|---|---|
| 100 | 0,110 R | ≈ 0,34 R |
| 300 | 0,064 R | ≈ 0,20 R |
| 1.000 | 0,035 R | ≈ 0,11 R |

Con stops de 0,5 a 3 ATR de 1 minuto (unos pocos puntos de ES), el costo de 1,10 puntos puede comerse **0,2 a 0,5 R** por operación. El borde **bruto** necesario sería de ~0,5 a 0,8 R, mucho más de lo que mostró cualquier idea intradía del proyecto. Lo esperable, dicho antes de correr: no pasa.

## 10. Plan walk-forward

- **Ningún parámetro se estima con los datos:** todos se fijan en §12 antes de congelar. No se reentrena nada por ventana.
- **Parte histórica (solo H8.3, descriptiva):** la concatenación de las **51 ventanas de validación** (`config/data_split.toml`: 24 meses de entrenamiento, 3 de validación, paso 3; 2013-02 → 2025-10), como en los programas 5 y 7. Los 24 meses de entrenamiento solo sirven de calentamiento. Se informa la fracción de ventanas con media > 0.
- **Parte hacia adelante (H8.1 y H8.2):** cada día es fuera de muestra por construcción. **Un solo análisis**, en el punto de corte de §11. No hay miradas intermedias al P/L. Si el dueño quisiera ventanas, se informan por trimestre como descriptivo, **en el análisis final**.
- **Si aparece la historia de GEX** (fuente paga aprobada): la parte histórica de H8.1 se evalúa en las mismas 51 ventanas, la regla se congela antes de cargar los datos de opciones, y el fuera de muestra sigue cerrado.

## 11. Reglas de corte

### 11.1 Antes de congelar (sin gastar)

- **El filtro de borde bruto (§7) no pasa:** el programa se cierra («descartada por el filtro»). No se compra nada ni se arma la recolección.
- **El conteo (§8.3) proyecta menos de 100 operaciones en 3 años** para una hipótesis: esa hipótesis no se congela («sin muestra»).
- **Ninguna fuente de opciones aprobada** (ADR): H8.1 y H8.2 no se congelan.

### 11.2 Durante la recolección

- **Faltan fotos en más del 5 % de los días hábiles** de un trimestre: se frena, se revisa y se informa. Los días faltantes no se rellenan.
- **El costo de los datos supera el tope** que fije el dueño: se frena la descarga (el importador corta solo, como en ADR 0011 y 0023).
- **Aparece un problema de licencia:** se frena, y los datos se borran si los términos lo piden.
- **No hay corte por P/L**: no se mira.

### 11.3 Punto de análisis (uno solo)

- Lo primero que pase entre **100 operaciones de H8.1** y **36 meses** de recolección. Si a los 36 meses no hay 100, la hipótesis se cierra «sin muestra», sin calcular P/L (el α ya pagado no vuelve: por eso §1 recomienda no congelar antes del conteo).
- Al correr: primero se imprimen las cantidades por mes. Si difieren en más de un 10 % de los conteos ciegos, se frena y se revisa el código.
- **Si no pasa:** se cierra. **No se prueban variantes** (otro k, otra tolerancia, otros niveles, otro supuesto de dealers, otro horizonte u objetivo) sobre estos datos.
- **Si pasa:** se informa al dueño. Pasar no habilita operar: hace falta un cambio de spec aparte y, para dinero real, un ADR de dos personas (`CLAUDE.md` §5).

### 11.4 Prohibido después de ver resultados

Cuenta como una prueba nueva, con su costo en el presupuesto: cambiar k, la tolerancia, los niveles, el supuesto de los dealers, `max_expiry_days`, la hora de la foto, la base, los umbrales de `[absorption]`, `opposite_ratio`, F1 a F6, el stop, el objetivo, `max_hold_bars`, los horarios, los costos, el estrés, el mínimo, el α o el N. Tampoco vale quedarse con un lado o un nivel porque dio mejor, ni presentar la mejor de varias corridas. **Errores de código:** se corrigen, se vuelve a correr y se informa con fecha, en una fila propia (`compara_con`).

### 11.5 Al congelar y al correr

- **Congelar (por hipótesis):** una sección «Decisiones del dueño» con sus palabras y la fecha (citadas en #1083); el filtro y el conteo con sus números; quitar «borrador»; `.sha256`; secciones `[rule_program8]` y `[program8]` en `config/research.toml` con los valores decididos y el `dsr_trials` que pida el CI; la **fila del libro** del presupuesto global.
- **Código (PRs aparte, después de congelar):** VWAP y bandas, GEX y niveles, y la absorción con trades, en Rust; la ingesta de la cadena y de los trades en Python; los contratos en `contracts/`; las fichas de módulo y `python3 tools/docs_index.py`.
- **Correr:** cada corrida con su hora (UTC) y su comando, y una fila en `docs/analysis/registro-de-resultados.csv` en el mismo PR que su informe.

## 12. Puntos abiertos para el dueño (todos **a congelar por el dueño**)

| # | Punto | Valor recomendado | Por qué | Estado |
|---|---|---|---|---|
| 1 | Qué hipótesis votan y cuánto apuestan | **Solo H8.1, 1,25 %**, y solo si pasa el filtro y el conteo; H8.2 descriptiva | El presupuesto alcanza para ~4 hipótesis en todo el proyecto; H8.2 no tiene muestra viable (§8.3) | **PENDIENTE de aprobación del dueño** |
| 2 | Fuente de la historia de GEX | **Medir gratis el costo de Databento OPRA** (`--estimate`) antes de decidir; si no, recolección hacia adelante | Si es barato, evita años de espera | **PENDIENTE** |
| 3 | Cómo vota H8.2 | La media > 0 vota; la mejora sobre H8.1 es un criterio | No gasta α extra | PENDIENTE |
| 4 | Fuente de la recolección hacia adelante | Databento OPRA o IBKR, con ADR; **no** Cboe diferido | Términos de Cboe (ADR 0012) | PENDIENTE |
| 5 | Datos tick (Databento `tbbo`/`trades`) | Resolver primero el ADR 0023 (costo medido, licencia leída); no bajar nada para este programa antes | El dueño no dio el OK | **PENDIENTE** |
| 6 | Banda | k = 2; 2,5 y 3 descriptivos | Lo que dice el reel | PENDIENTE |
| 7 | Niveles y tolerancia | 6 niveles (§3.3), 4 ticks | «Cerca de un strike» con cualquier strike no discrimina | PENDIENTE |
| 8 | Supuesto de los dealers y vencimientos | Largos en calls y cortos en puts; 0 a 60 días | Es el estándar de los GEX públicos; es un supuesto | PENDIENTE |
| 9 | Definición de la absorción | `[absorption]` con volumen agresivo + `opposite_ratio` 0,5 (§3.4), **o** la de la lección 11.4 | Reusar lo aprobado; un solo parámetro nuevo | PENDIENTE |
| 10 | Reglas de operación | §3.5: entrada `t + 1`, stop extremo + 2 ticks, objetivo el VWAP fijo, 60 velas, 0,5 a 3 ATR, una por lado y sesión, 10:00 a 15:00 ET | Pocas decisiones; horizonte corto como el reel | PENDIENTE |
| 11 | Costos | **CFD de IG vota** (C = 1,10), × 1,5 vota; futuros descriptivo | El vehículo del proyecto es el CFD | PENDIENTE |
| 12 | Filtro de borde bruto | **Autorizar** el cálculo de σ_h de 60 velas de 1 m (§7), con IC = 0,05 | Gratis, sin señal, y casi seguro decide el programa | **Autorizado el 01-12-2026** («Correr solo el filtro (Recommended)»). **No pasa** (0,48 × C), §7.8 |
| 13 | Conteo previo | **Autorizar** contar los cierres en la banda de 2σ en la historia (§8.3), sin P/L | Sin esto, la muestra es una adivinanza | **No se corre** (el dueño autorizó solo el filtro; el programa se cerró) |
| 14 | Punto de análisis | 100 operaciones o 36 meses (§11.3) | Una sola mirada, sin inflar el error | PENDIENTE |
| 15 | Generador y semilla | SplitMix64, semilla 20261125 | La de los programas 4, 5 y 7 | PENDIENTE |

## 13. Referencias

- Reel de Flowread («VWAP deviation fade»), pasado por el dueño el 01-12-2026. No es evidencia.
- Lección 11.3 (`docs/academia/nivel-11-3-gex.md`): GEX, supuestos, evidencia (Ni, Pearson, Poteshman y White, 2021; Baltussen, Da, Lammers y Martens, 2021; Barbon y Buraschi, 2021), y por qué hoy no hay datos de opciones.
- ADR 0011 (Databento), ADR 0012 (Tesoro y VIX, términos de Cboe), ADR 0023 (datos tick, propuesta).
- `docs/analysis/2026-11-regla-presupuesto-global.md` (§3.2 costo, §3.3 estimación previa).
- `docs/analysis/2026-11-programa-7-niveles-flujo-preregistro.md` y `2026-11-programa-7-filtro-y-conteo.md` (σ de 2 h del ES, C del CFD, H7.3 sin muestra).
- Registro de resultados: R017, R020, R026, R035.
- Grinold, R. C. y Kahn, R. N. (2000). *Active Portfolio Management*, 2.ª ed. (cota `E ≈ IC × σ`).
