# Programa 7: pre-registro (borrador). Niveles de sesión con flujo estimado y absorción (US500, US100, US30)

> **Estado: CERRADO sin congelar (30-11-2026).** Decisión del dueño (multiple choice): «Cerrar el programa 7». H7.1 y H7.2 descartadas por el filtro de borde bruto y H7.3 sin muestra; presupuesto intacto. Ver `2026-11-programa-7-filtro-y-conteo.md`.
>
> Antes: **BORRADOR, sin congelar** (Issue #1013). Escrito por un agente de IA (Claude Code) el 30-11-2026. Pedido del dueño, 30-11-2026, en #1013 (multiple choice): a «¿cuáles registro como hipótesis para investigar?» respondió «todo lo que vos sugieras».
>
> **Mientras sea borrador no se corre nada** con estas reglas: ni backtests ni ningún P/L. El 30-11-2026 el dueño autorizó solo el filtro de borde bruto y el conteo previo (§13). No hay `.sha256`, no hay fila en el libro del presupuesto global y no hay secciones activas en `config/`. Las secciones propuestas de `config/research.toml` están **comentadas** (nadie las lee). Las elecciones están en la tabla de §12 (en **PENDIENTE** las que el dueño todavía no decidió), con el valor recomendado y por qué. Congelar cada hipótesis pide la aprobación explícita del dueño, citada con sus palabras y la fecha (modo de un solo constructor, `CLAUDE.md`).
>
> **Filtro y conteo (30-11-2026, [`2026-11-programa-7-filtro-y-conteo.md`](2026-11-programa-7-filtro-y-conteo.md)):** H7.1 y H7.2 **no pasan el filtro de borde bruto** (borde bruto 1,18 y 1,19 veces el costo; pide 2) y H7.3 **no tiene muestra** (0 operaciones). Ninguna se congela ni paga; cerrar el programa lo decide el dueño.
>
> Para escribir esto **no se consultó la base de datos**: los tamaños de muestra de §8 son estimaciones gruesas con los rangos de datos ya documentados (`config/databento.toml`, `config/data_split.toml`, programa 5 §7), no conteos.
>
> Método y formato: los pre-registros del programa 5 (`2026-11-programa-5-fvg-preregistro.md`) y del programa 6 (`2026-11-programa-6-tendencia-preregistro.md`), y la regla del presupuesto global (`2026-11-regla-presupuesto-global.md`). Origen de las ideas: #967 (videos del dueño, lecciones 11.5 a 11.7) y #916 (detector de absorción, lección 11.4).

Nada de esto es una recomendación de operar. Los resultados pasados no prometen ningún resultado futuro. Nada de esto toca dinero real (`CLAUDE.md` §5): aunque una hipótesis pase, queda en simulación.

## Resumen simple

**De dónde sale.** Dos videos que pasó el dueño (#967) dicen: los **niveles** de la sesión (máximo y mínimo de la noche y del día anterior, bordes del área de valor) dicen **dónde** puede girar el precio, y el **flujo de órdenes** (delta, absorción) dice **qué** pasa cuando llega. Las afirmaciones de los videos ("+20 puntos") no están verificadas.

**Qué se quiere saber (tres preguntas, una por idea):**

1. **H7.1 (nivel + agotamiento).** Cuando una vela de 15 minutos toca un nivel de la sesión y el delta **estimado** de las últimas 3 velas muestra que el lado que empujaba se está quedando sin fuerza, ¿operar el rebote gana después de costos?
2. **H7.2 (divergencia cerca de un nivel).** Cuando el precio hace un máximo más alto (confirmado) pegado a un nivel de la sesión pero el delta **estimado** acumulado del día no lo acompaña, ¿operar el giro gana después de costos?
3. **H7.3 (absorción en un nivel).** Cuando una vela de 15 minutos tiene mucho volumen **real** y casi no se mueve, justo en un nivel de la sesión (el detector de #916), ¿operar el giro gana después de costos?

**Lo honesto, antes que nada (§9):** las tres son intradía en 15 minutos, y en 15 minutos los costos pesan entre 0,10 y 0,18 R por operación; ninguna idea probada hasta hoy pasó (autoanálisis §4; R001–R009, R014–R017, R019–R020, R027–R038). El **filtro de borde bruto** (§7), que se corre **antes** de gastar presupuesto, probablemente descarte las tres con el IC por defecto (0,05). Eso no cuesta nada y es la respuesta esperable. Y de las tres, la **más débil es H7.2**: depende de sumar el delta estimado de muchas velas, y el delta estimado desde velas tiene un error grande.

**Cuántos casos habría** (§8, estimación sin consultar datos): del orden de **150 a 600 operaciones por índice** en H7.1, **300 a 1.200** en H7.2 y **30 a 300** en H7.3. H7.3 puede no llegar al mínimo.

## 0. Pedido, alcance y relación con lo ya probado

- **Pedido del dueño** (Alexei), 30-11-2026, en #1013, citado arriba. **No es una aprobación de congelar:** cada hipótesis se congela por separado, con los puntos de §12 decididos.
- **Solo futuros con volumen real:** ES (US500), NQ (US100) e YM (US30) de Databento (`GLBX.MDP3`, `c.0`), los tres instrumentos con tick en `config/session_flow.toml` (`ticks`). El CFD de IG no trae volumen: sin volumen no hay delta estimado ni absorción (`session_flow.rs`, `absorption.rs`: «no se inventa»). RTY (US2000) y FDAX (DE40) quedan fuera: no tienen tick en `[session_levels]` ni sesión aprobada para este uso (punto 2).
- **Lo que ya se probó parecido y no pasó** (para no repetir sin saberlo):
  - **H4.3** (R033): vuelta al área de valor del día anterior con "volumen eficiente", en NQ. Pierde y no llega a 100 operaciones. Comparte con H7.1 y H7.3 los bordes del área de valor como nivel; difiere en el disparador (H4.3 usaba volumen contra su media; acá, delta estimado o absorción).
  - **Ronda 3, cruce de número redondo** (M1, R020): niveles sin flujo. No pasa.
  - **H5.1** (R035): reacción al primer toque de un FVG contra un placebo. Reacciona un poco **menos** que el placebo.
  - Lectura conjunta: tocar un nivel, por sí solo, no mostró ventaja en estos datos. Lo único nuevo acá es la **condición de flujo**. Por eso cada hipótesis trae su **control sin flujo** (§3.5).

## 1. Presupuesto de error (presupuesto global) y N

- **Regla:** la del presupuesto global (#660, adoptada en #690; `config/research.toml` `[alpha_budget]`; libro en `registro-de-resultados.md`, "Presupuesto global"). No hay "5 % nuevo" para este programa.
- **Estado del libro al escribir esto (30-11-2026):** `W = 4,7500 %` (solo la fila de inicio de la época). **Se vuelve a leer al congelar**: si antes se congela otra hipótesis, `W` cambia.
- **Apuesta pedida (no tomada) por hipótesis:** `α_j = mín(1,25 %, W/(1 + W))`, unilateral. Con `W = 4,75 %` es **1,25 %** y paga `1,25 / 98,75 = 1,2658 %` al congelarse, pase o no, y aunque después no se corra.

| Si se congelan… | W antes | W después | Qué queda |
|---|---|---|---|
| Ninguna (las tres descartadas por el filtro, §7) | 4,7500 % | 4,7500 % | Todo |
| Una (recomendado si pasa el filtro: H7.3, o H7.1) | 4,7500 % | 3,4842 % | ~3 hipótesis más para todo el proyecto |
| Dos (H7.1 y H7.3) | 4,7500 % | 2,2184 % | ~2 |
| Las tres | 4,7500 % | 0,9525 % | ~1 (la 4.ª apuesta ya sería 0,94 %) |

- **Recomendación (punto 1):** pedir **1,25 %** solo para las que pasen el filtro de borde bruto, en este orden de prioridad: **H7.3, H7.1, H7.2**. **H7.2 sin voto** (solo descriptiva, no gasta) salvo que el dueño diga lo contrario: es la más débil (§9) y gastar casi un tercio del presupuesto que queda en ella es caro. Apostar menos de 1,25 % se puede, pero con la muestra de §8 quita casi todo el poder (§10).
- **N del Sharpe deflactado:** el que pide el CI al congelar (`tools/research/check_dsr_trials.py`: base 344 + filas de ML + hipótesis que votan). Se escribe en `dsr_trials` de `[rule_program7]` al congelar. Solo descriptivo en este programa (no vota, §6.2).

## 2. Lo que viene de los programas anteriores sin cambios

- **Período de evaluación:** la concatenación de las **51 ventanas de validación** del walk-forward (`config/data_split.toml`: 24 meses de entrenamiento, 3 de validación, paso 3): **01-02-2013 → 01-11-2025** (153 meses), como el programa 5.
- **Walk-forward:** ninguna hipótesis tiene parámetros que se estimen con los datos (todos se fijan en §12 antes de correr). Por eso no se reentrena nada por ventana: los 24 meses de entrenamiento se usan solo para el calentamiento (ATR, mediana de volumen, perfil del día anterior), y el resultado de cada ventana de validación se informa como descriptivo (fracción de ventanas con media > 0). Si el dueño quisiera estimar algo (por ejemplo un umbral), se estima solo con el entrenamiento de cada ventana y eso pasa a ser otra hipótesis.
- **Fuera de muestra:** desde el **01-11-2025** no se carga, no se mira y no se usa (las consultas llevan `start_at < '2025-11-01'`). Una operación cuenta solo si su salida ocurre antes de esa fecha. Las velas de IBKR (MES, MNQ, desde el 14-09-2026) están todas en el fuera de muestra: **no se usan**. Usar el fuera de muestra pide la aprobación del dueño, una sola vez, con la regla congelada.
- **Mitades:** **02-2013 → 12-2020** y **01-2021 → 10-2025** (`second_half_from = "2021-01-01"`).
- **Estrés de costos:** × 1,5 vota; × 2 solo se informa.
- **Sharpe deflactado** (`research::stats::deflated_sharpe`), umbral 0,95, solo descriptivo.
- **Test de suerte** con SplitMix64, semilla **20261125** (solo reporte).
- Estadística en `f64`; precios, P/L y costos en `Decimal`; horas en UTC.

## 3. Datos y definiciones comunes

### 3.1 Velas

- **Velas de 15 minutos** de `futures_candles` (`source = 'databento'`), armadas desde `futures_bars_1m` (#259), con `contract_id` y **volumen real**. Datos desde el 02-01-2011 (ES, NQ, YM: `config/databento.toml`, programa 6 §3.2). Conexión de solo lectura. Las velas se identifican por su hora de inicio.
- **Sesión:** la de `config/sessions.toml` (XNYS, 09:30–16:00 hora de Nueva York, feriados incluidos), en UTC con la zona horaria; el cambio de horario se resuelve solo. Son **26 velas de 15 m** por sesión completa.
- **ATR:** el de Wilder de 14 velas de 15 m (`config/patterns.toml` `candles.atr_period`, el mismo de `[absorption] atr_period`).

### 3.2 Niveles (los del motor, sin cambios)

De `cfds_liquidity::session_flow::session_levels` con `config/session_flow.toml` `[session_levels]`. Este programa usa **seis**:

| Nivel | Qué es | Existe desde |
|---|---|---|
| `on_high`, `on_low` | Máximo y mínimo de las velas entre el cierre anterior y la apertura (las que haya) | La apertura |
| `pd_high`, `pd_low` | Máximo y mínimo de la sesión anterior (necesita todas sus velas) | El cierre anterior |
| `pd_vah`, `pd_val` | Bordes del área de valor del 70 % de la sesión anterior (`value_area = 0,7`, casillero `profile_bin_fraction = 0,0002` y tick del futuro) | El cierre anterior |

Quedan fuera (punto 3): el POC (no es un borde: el precio suele cruzarlo varias veces por sesión) y el ORB y el initial balance (nacen dentro de la sesión, a las 10:00 y 10:30, y el ORB ya se probó en la ronda 1, R014).

### 3.3 Flujo estimado (H7.1 y H7.2) y absorción (H7.3)

- **Delta estimado** de una vela (`estimated_delta`): `V × (2C − H − L) ÷ (H − L)`; 0 si `H = L`. **No es delta**: reparte el volumen según dónde cerró la vela (§9).
- **Toque** (`session_flow`): el nivel ya existía al empezar `t` y `L[t] − tol ≤ nivel ≤ H[t] + tol`, `tol = 0,1 × ATR[t]` (`[flow] touch_tolerance_atr`). Solo velas de la sesión.
- **Agotamiento** (`[flow] exhaustion_bars = 3`): las 3 últimas velas de la sesión hasta `t` tienen delta estimado del mismo signo y cada `|delta|` es menor que el anterior. Vendedor: deltas < 0 y `C[t] ≥ nivel`; comprador: deltas > 0 y `C[t] ≤ nivel`.
- **Divergencia** (`session_flow`, pivotes de `cfds-patterns` con `[pivots] strength = 3`): `t` confirma un pivote P2 y el pivote anterior del mismo tipo P1 también es de la sesión del día; bajista: máx. P2 > máx. P1 y acumulado(P2) < acumulado(P1); alcista: el espejo.
- **Absorción** (`cfds_liquidity::absorption::absorptions`, `config/liquidity.toml` `[absorption]`, valores aprobados por el dueño el 30-11-2026, #1009): `V[t] ÷ mediana(V de las 20 velas anteriores) ≥ 2`; `H − L ≤ 0,5 × ATR(14)`; y un nivel que ya existía al empezar `t` queda en la mecha de abajo (soporte) o de arriba (resistencia), con `tol = 0,1 × ATR`. El giro (`confirm_bars = 3`) es contexto, no condición.

Este programa **no cambia** ninguna de esas definiciones ni sus valores. Lo único que agrega son **filtros** que eligen qué eventos entran (F1 a F6) y las reglas de operación (§3.4).

### 3.4 Filtros comunes

- **F1. Sin vencimientos:** las velas que forman el nivel (sesión anterior y overnight), las velas que mira la señal (las 3 del agotamiento, P1 a la confirmación de P2, las 20 de la mediana de volumen) y las de la operación son del **mismo `contract_id`**. Un nivel del contrato viejo no vale en el nuevo (la base lo corre).
- **F2. Semana del vencimiento** (solo H7.3, punto 9): se excluyen los 5 días hábiles anteriores a un cambio de `contract_id`. Con `c.0` el volumen se muda al contrato siguiente antes del vencimiento y el volumen relativo del contrato que vence se deforma.
- **F3. Dentro del período:** la vela de la señal empieza en o después del 01-02-2013 y la salida ocurre antes del 01-11-2025.
- **F4. Horario:** la vela de la señal es de la sesión y la de entrada empieza al menos **30 minutos antes del cierre** (`last_entry_minutes_before_close`, como el programa 4).
- **F5. Un evento por nivel y sesión:** solo el **primer** evento de cada nivel en cada sesión (en H7.2, la primera divergencia de cada lado en cada sesión).
- **F6. Una posición por instrumento:** si hay una operación abierta, los eventos nuevos de ese instrumento se descartan (se cuentan aparte).

### 3.5 Reglas de operación (comunes a las tres)

Para el lado largo; el corto es el espejo exacto.

- **Decisión al cierre de `t`, entrada en la apertura de `t + 1`** (precio del futuro; sin look-ahead, `CLAUDE.md` §5b).
- **Stop:** `S = mín(L[t], nivel) − 0,1 × ATR[t]` (`stop_buffer_atr`, la misma tolerancia del toque). En H7.2 el nivel es el mínimo de P2.
- **Riesgo:** `R = entrada − S`. Si `R < 0,5 × ATR[t]` se lleva a `0,5 × ATR[t]` (`min_stop_atr`, para que el costo no sea casi todo el riesgo). Si `R > 2 × ATR[t]` o `entrada ≤ S` (hueco a través del stop), **no se opera** y se cuenta aparte (`max_stop_atr`).
- **Objetivo:** `entrada + 1,5 × R` (`target_r`, el del programa 4).
- **Salida por tiempo:** al cierre de la **8.ª vela** desde la entrada (2 horas, el horizonte del programa 5) o en la apertura de la última vela de 15 m de la sesión (`exit_minutes_before_close = 15`), lo que llegue primero. **Nunca se queda de noche**: financiación 0.
- **Dentro de una vela:** si una vela toca stop y objetivo, cuenta el **stop** (conservador). Si abre más allá del stop, sale a la apertura (peor que el stop).
- **Tamaño:** 1 contrato, resultado en **R neto** (P/L en puntos − costos, ÷ R). El riesgo del motor (`config/risk.toml`) no se usa en la prueba; si algo pasa y llega al paper, pasa por el módulo de riesgo sin atajos (`CLAUDE.md` §5).
- **Control sin flujo** (sin voto, criterio 3 de §6.1): la **misma** regla, en los **mismos** niveles, con F1 a F6, pero sin la condición de flujo: el primer toque de cada nivel en cada sesión (en H7.2: la primera confirmación de un pivote P2 que toca un nivel, sin pedir divergencia). Dirección: largo si `C[t] ≥ nivel` (el nivel quedó abajo), corto si `C[t] ≤ nivel`. Sirve para saber si el flujo **agrega** algo al nivel.

### 3.6 Costos

- **Escenario que vota: CFD de IG**, que es el vehículo del proyecto. La regla del presupuesto global §3.2: `C = spread + slippage`, con `spread_typical_points` de `config/instruments.toml` (sesión de contado: US500 0,9, US100 1,6, US30 3,7), `slippage = 0,1 × spread + 1 tick` por lado (`config/backtest.toml` `[costs]`), comisión 0, **0 noches**:

| Instrumento | C (ida y vuelta, × 1) | C × 1,5 (vota) | C × 2 (se informa) |
|---|---|---|---|
| US500 | 1,10 puntos | 1,65 | 2,20 |
| US100 | 2,12 puntos | 3,18 | 4,24 |
| US30 | 4,64 puntos | 6,96 | 9,28 |

- Se aplican sobre los movimientos del **futuro** (el CFD sigue al futuro; dentro de 2 horas la base casi no cambia, programa 5 §2).
- **Escenario de futuros** (sin voto): 1 tick de spread más la comisión de `config/futures_contracts.toml`, solo como descriptivo (punto 8).

## 4. H7.1 Rebote en un nivel de la sesión con agotamiento del delta estimado

**Hipótesis:** en velas de 15 m de ES, NQ e YM, entrar en `t + 1` a favor del rebote cuando la vela `t` toca uno de los seis niveles de §3.2 **y** tiene agotamiento del lado contrario (`FlowBar.exhaustion` del motor) da un **R neto medio > 0** después de costos.

- **Evento:** vela `t` de la sesión con `FlowBar.exhaustion = Sellers` (largo) o `Buyers` (corto) para al menos uno de los seis niveles tocados que cumple la condición del cierre (§3.3). Si toca varios, el nivel de la operación es el más cercano a `C[t]` (para el stop y para F5).
- **Reglas:** las de §3.5, con F1, F3 a F6.
- **Vota:** §6.1.

## 5. H7.2 Divergencia del delta estimado cerca de un nivel

**Hipótesis:** en velas de 15 m de ES, NQ e YM, entrar en contra del último impulso cuando se confirma una divergencia del delta estimado acumulado (`FlowBar.divergence` del motor) **y la vela del pivote P2 tocó** uno de los seis niveles de §3.2 da un **R neto medio > 0** después de costos.

- **Evento:** vela `t` = la de confirmación de P2 (P2 + 3 velas, `strength = 3`), con `divergence = Bearish` (corto) o `Bullish` (largo), y P2 tocó un nivel (toque de §3.3 en la vela de P2, con el ATR de P2). "Cerca de un nivel" se define así a propósito: no agrega un parámetro de distancia nuevo (punto 6).
- **Stop:** detrás del extremo de P2: corto `S = máx. P2 + 0,1 × ATR[t]`; largo el espejo. Resto de §3.5.
- **Ojo con la demora:** la confirmación llega 3 velas (45 minutos) después del pivote. Para entonces el precio puede estar lejos del extremo; `max_stop_atr = 2` descarta los casos donde el stop quedó demasiado lejos (se cuentan aparte).
- **Vota:** §6.1, si el dueño le da voto (recomendado: **sin voto**, punto 1).

## 6. H7.3 Absorción con velas en un nivel de la sesión

**Hipótesis:** en velas de 15 m de ES, NQ e YM, entrar en `t + 1` a favor del giro cuando la vela `t` es una **absorción** del detector del motor (§3.3) en uno de los seis niveles de §3.2 (soporte → largo; resistencia → corto) da un **R neto medio > 0** después de costos.

- **Niveles que se le pasan al detector:** solo los seis de §3.2 (`AbsorptionLevel` con `exists_from` y activos hasta el cierre de la sesión); **sin** los soportes y resistencias de pivotes (`pivots = None`), para que H7.1 y H7.3 miren los mismos niveles (punto 7).
- **Sin esperar el giro** (punto 10): se entra en `t + 1`. Esperar la confirmación (`confirm_bars = 3`) agrega hasta 45 minutos de demora y otra decisión; la entrada después del giro confirmado va como descriptivo.
- **Filtro del volumen de la apertura** (punto 9, **importante**): la mediana de las 20 velas anteriores mezcla velas de la noche (poco volumen) con las de la sesión. En las primeras horas de la sesión casi cualquier vela tiene volumen relativo ≥ 2 contra esa mediana, y la condición 1 del detector deja de decir algo. **Recomendación:** además del detector (que no cambia), pedir **F7:** `V[t] ≥ 2 × mediana del volumen de la misma franja de 15 m en las 20 sesiones anteriores` (mismo contrato o, si cruza un vencimiento, sin evento). Es un filtro que solo saca eventos. Alternativa: usar el detector solo y anotar el sesgo.
- **Reglas:** las de §3.5, con F1 a F7.
- **Vota:** §6.1.

## 6.1 Criterios para pasar (comunes a H7.1, H7.2 y H7.3; cada una que vota, todos)

1. **Significativa:** serie **mensual** del R neto medio por operación, con los tres instrumentos juntos (cada mes, el promedio de las operaciones de ese mes; un mes sin operaciones no entra); t unilateral de la media > 0, error estándar de **Newey-West de 3 rezagos** (la función de `research::stats` del programa 5), p < `α_j` del libro al congelar.
2. **Estrés de costos:** la media sigue **> 0** con los costos × 1,5.
3. **Agrega al nivel:** la media del R neto **supera** a la del control sin flujo (§3.5) en el mismo período. Sin prueba aparte (no gasta).
4. **Mitades:** media > 0 en 02-2013 → 12-2020 y en 01-2021 → 10-2025.
5. **Instrumentos:** media > 0 en al menos **2 de los 3** (ES, NQ, YM) por separado.
6. **Muestra mínima:** al menos **100 operaciones por instrumento** (el mínimo de los programas anteriores, punto 11). Si en el conteo previo (§8) no llega, la hipótesis **no se congela** (no paga).

## 6.2 Descriptivo (comunes, sin voto)

- Operaciones por instrumento, año, lado, nivel y franja horaria (primera hora / resto); cuántas se perdieron por cada filtro y por `max_stop_atr`.
- R bruto y neto, tasa de aciertos con IC de Wilson, R medio por tipo de salida (stop, objetivo, tiempo, cierre).
- Costo medio en R (cuánto del riesgo se come el costo).
- Por ventana de validación del walk-forward: fracción de ventanas con media > 0.
- Escenario de futuros (punto 8). Costos × 2.
- H7.3: entrada después del giro confirmado; volumen relativo con y sin F7.
- Sharpe deflactado con el N al congelar; test de suerte (SplitMix64, semilla 20261125, 1.000 repeticiones).

## 7. Paso previo: filtro de borde bruto (se corre **antes** de congelar, no gasta)

Regla del presupuesto global §3: `E_bruto ≥ k × C`, `k = 2` (`edge_cost_factor`).

1. **Estimación previa.** No hay literatura con cita para estas reglas exactas: los videos no son evidencia (Video 2 es publicidad y sus gráficos dicen *ILLUSTRATION*). Entonces vale la cota `E_bruto ≈ IC × σ_h` con **IC = 0,05** (`default_ic`, sin cita). Ajustar el IC hasta que pase está prohibido (regla §3.3).
2. **σ_h** = desvío estándar del cambio de precio del futuro, en puntos, de **8 velas de 15 m** (el horizonte de §3.5), con velas de la sesión, en el período de §2, por instrumento. Es un dato descriptivo que **no usa la señal**. Lo corre un agente **solo después** de que el dueño autorice este paso (punto 13), con una conexión de solo lectura, y lo anota en este archivo antes de congelar.
3. **C** = el de §3.6 (× 1).
4. **Umbral, solo con `config/`** (no usa datos): la hipótesis entra si `σ_h ≥ k × C ÷ IC = 40 × C`:

| Instrumento | C | σ_h mínimo para pasar |
|---|---|---|
| US500 (ES) | 1,10 | **44 puntos** en 2 horas |
| US100 (NQ) | 2,12 | **84,8 puntos** |
| US30 (YM) | 4,64 | **185,6 puntos** |

5. **Qué esperar (aviso, no es el filtro):** con volatilidades públicas típicas de estos índices entre 2013 y 2025 (≈ 0,8–1,2 % por día), el movimiento de 2 horas en la sesión queda, a ojo, **entre un tercio y tres cuartos** de esos umbrales. Si eso se confirma, **las tres hipótesis quedan descartadas por el filtro**, no se congelan y no gastan nada. El número que vale es el del paso 2, no este.
6. **Cómo se decide:** el filtro se aplica **por hipótesis** con los tres instrumentos juntos (σ_h y C promediados con el peso de cada instrumento en la muestra estimada, punto 13); si no pasa, se anota acá y en #1013 como «descartada por el filtro», con sus números.
7. **Lo que no vale:** alargar el horizonte, cambiar de instrumento o sacar uno **después** de ver σ_h para que pase. El horizonte (8 velas) y los instrumentos quedan fijos antes de calcularlo.

## 8. Tamaño de muestra (estimación, sin consultar datos)

Base documentada: 153 meses × ~21 sesiones ≈ **3.200 sesiones** por instrumento; 26 velas de 15 m por sesión ≈ **83.000 velas de sesión** por instrumento.

| Hipótesis | Supuesto grueso | Operaciones por instrumento | Las tres juntas |
|---|---|---|---|
| H7.1 | ~6 velas por sesión tocan alguno de los 6 niveles; el patrón de 3 deltas del mismo signo y cada vez más chicos sale en ~1/24 de las velas si fueran al azar; la condición del cierre, la mitad; F5 y F6 sacan otro poco | **150 a 600** | 450 a 1.800 |
| H7.2 | 2 o 3 pivotes por lado por sesión con `strength = 3`; la mitad con extremo más alto/bajo; la mitad con acumulado contrario; ~25 % con P2 en un nivel | **300 a 1.200** | 900 a 3.600 |
| H7.3 | Mucho volumen **y** poco rango casi no van juntos: ~0,2–1 % de las velas con F7; ~25 % en un nivel | **30 a 300** | 90 a 900 |

- El error de estas cifras es de un factor 2 o 3. **Antes de congelar** (y antes del filtro), si el dueño lo autoriza (punto 12), se **cuentan** los eventos y operaciones por instrumento y año con las funciones del motor, como en el programa 5 §7: solo cantidades, sin precios después de la entrada, sin P/L ni ningún resultado.
- **Riesgo concreto:** H7.3 puede quedar debajo de 100 por instrumento. Si pasa, no se congela.

## 9. Cuál es la idea más débil, y por qué

**El delta estimado desde velas no es delta.** El delta real es la suma, operación por operación, del volumen comprado por el agresor menos el vendido. Con una vela de 15 minutos solo hay apertura, máximo, mínimo, cierre y volumen total; la fórmula reparte el volumen según dónde cerró la vela. Una vela que cierra en su máximo se cuenta como "todo compra" aunque la mayoría del volumen haya sido venta agresiva absorbida más abajo.

- La literatura de clasificación de operaciones encuentra que repartir el volumen de una barra entera (*bulk volume classification*, Easley, López de Prado y O'Hara, 2012) acierta el lado bastante peor que clasificar operación por operación, y peor cuanto más larga es la barra (Chakrabarty, Pascual y Shkilko, 2015). La fórmula del motor es aún más simple (la posición del cierre). **No se midió cuánto se equivoca en nuestros datos:** no tenemos operaciones con lado del agresor para 2013–2025 (habría que comprar otro esquema de Databento; no está ni presupuestado ni verificado en su documentación para este uso).
- **H7.2 es la más débil:** usa el **acumulado** del día. El error de cada vela se **suma** en decenas de velas, y la divergencia compara dos acumulados ruidosos. Además, la confirmación del pivote llega 45 minutos tarde. Es la que menos chance tiene de medir lo que dice medir.
- **H7.1 es intermedia:** usa 3 deltas seguidos (signo y tamaño). El error no se acumula tanto, pero "cada vez más chico" con tres números ruidosos sale seguido por azar (§8: ~1/24).
- **H7.3 es la más sólida en datos:** no usa el delta estimado. Usa volumen **real** y rango, que son exactos. Lo que no tiene es el lado (quién absorbe a quién): eso lo pone la posición del nivel. Su riesgo es la muestra (§8) y el sesgo del volumen de la apertura (F7).
- Por eso el orden de prioridad del punto 1 es **H7.3, H7.1, H7.2**, y la recomendación de dejar **H7.2 sin voto**.

## 10. Poder

Con `α = 1,25 %` unilateral (z ≈ 2,24) y un desvío de ~1,2 R por operación (objetivo 1,5 R, stop 1 R, salida por tiempo):

| Operaciones (las tres juntas) | Error estándar de la media | R neto medio para 80 % de poder |
|---|---|---|
| 300 | 0,069 R | ≈ 0,21 R |
| 900 | 0,040 R | ≈ 0,12 R |
| 1.800 | 0,028 R | ≈ 0,09 R |

Con un costo que, con stops de 0,5 a 1 ATR de 15 m, puede ser de 0,15 a 0,4 R por operación, el borde **bruto** tendría que ser de ~0,3 a 0,6 R. Es mucho más de lo que mostró cualquier idea intradía del proyecto. Lo dice antes de correr: lo esperable es que no pase.

## 11. Reglas generales del programa

### 11.1 Criterios para cortar (sin gastar o dejando de gastar)

- **Antes de congelar:** si el filtro de borde bruto (§7) no pasa, o el conteo (§8) da menos de 100 operaciones en algún instrumento, la hipótesis **no se congela** y queda anotada como «descartada por el filtro» o «sin muestra». No paga.
- **Al correr:** la corrida imprime primero la cantidad de eventos y operaciones por instrumento y año; si difiere del conteo previo en más de un 10 %, se frena y se revisa el código antes de calcular resultados.
- **Si no pasa:** la hipótesis se cierra. **No se prueban variantes** (otros niveles, otro `exhaustion_bars`, otra tolerancia, esperar el giro, otro objetivo) sobre estos datos.
- **Si pasa:** se informa al dueño; él decide si se mira el fuera de muestra (una vez, con la regla congelada). Pasar no habilita operar: un cambio de spec aparte y, para dinero real, un ADR de dos personas (`CLAUDE.md` §5).

### 11.2 Prohibido después de ver resultados

Cuenta como prueba nueva, con su costo en el presupuesto: cambiar los niveles, la tolerancia, `exhaustion_bars`, la fuerza de los pivotes, los umbrales de `[absorption]`, F1 a F7, el stop, `min_stop_atr`, `max_stop_atr`, el objetivo, la salida por tiempo, el horario, los costos, el estrés, las mitades, los mínimos, el α o el N; quedarse con un instrumento, un lado, un nivel o una franja porque dio mejor; mirar el fuera de muestra sin aprobación; volver a correr con otra regla y presentar la mejor. **Errores de código:** se corrigen, se vuelve a correr y se informa con fecha, con fila propia (`compara_con`), como R034 → R035.

### 11.3 Al congelar y al correr

- **Congelar (por hipótesis):** sección «Decisiones del dueño» con sus palabras y la fecha (citadas en #1013); conteo previo y filtro de borde bruto con sus números; quitar "borrador" de lo congelado; `.sha256`; **descomentar** `[rule_program7]` y `[program7]` en `config/research.toml` con los valores decididos y el `dsr_trials` que pida el CI; **fila del libro** del presupuesto global (`W` antes, `α_j`, costo, `W` después). `config/session_flow.toml` y `config/liquidity.toml` **no cambian**.
- **Código:** un ejemplo nuevo `programa_7` en `engine/crates/backtest/examples/` que llama a `session_levels`, `session_flow` y `absorptions` del motor (sin copiar definiciones); la regla de operación, F1 a F7 y el control son funciones puras con tests (no repintado, vencimientos, velas faltantes, hueco a través del stop, stop y objetivo en la misma vela).
- **Correr:** cada corrida con su hora (UTC) y su comando; fila en `docs/analysis/registro-de-resultados.csv` en el mismo PR que su informe.

## 12. Puntos abiertos para el dueño (todos **a congelar por el dueño**)

| # | Punto | Valor recomendado | Por qué | Estado |
|---|---|---|---|---|
| 1 | Qué hipótesis votan y cuánto apuestan | **H7.3 y H7.1** con **1,25 %** cada una (en ese orden), solo si pasan el filtro y el conteo; **H7.2 sin voto** | El presupuesto alcanza para ~4 hipótesis en todo el proyecto (§1); H7.2 es la más débil (§9) | APROBADO (30-11-2026, #1013): «H7.3 y H7.1; H7.2 solo descriptiva» |
| 2 | Instrumentos | **ES, NQ, YM** (US500, US100, US30), juntos | Son los que tienen tick en `[session_levels]` y volumen real desde 2011 | PENDIENTE |
| 3 | Niveles | Los **seis** de §3.2 (overnight, día anterior, VAH y VAL) | Los que nombra #1013; POC, ORB e IB fuera (se superponen con lo ya probado o nacen dentro de la sesión) | PENDIENTE |
| 4 | Timeframe | **15 m** | Es el del ATR del toque (`[flow]`) y de la lección 11.7; 5 m tendría más costos por R | PENDIENTE |
| 5 | Reglas de operación | §3.5: entrada `t + 1`, stop 0,1 ATR detrás, `min_stop_atr` 0,5, `max_stop_atr` 2, objetivo 1,5 R, salida 8 velas o cierre de sesión, nunca de noche | Valores ya usados en los programas 4 y 5 (objetivo, horizonte, horario) y la tolerancia aprobada (#979) | PENDIENTE |
| 6 | "Cerca de un nivel" en H7.2 | La vela de **P2 toca** un nivel (toque del motor) | No agrega un parámetro de distancia | PENDIENTE |
| 7 | Niveles de H7.3 | Solo los seis de §3.2, **sin** pivotes | Mismos niveles que H7.1: se comparan entre sí | PENDIENTE |
| 8 | Costos | **CFD de IG vota** (§3.6), × 1,5 vota; futuros solo descriptivo | El vehículo del proyecto es el CFD | PENDIENTE |
| 9 | Filtros de volumen de H7.3 | **F2** (sin la semana del vencimiento) y **F7** (volumen ≥ 2 × la mediana de la misma franja en 20 sesiones) además del detector | Sin F7, en la mañana casi toda vela pasa la condición 1 (§6) | APROBADO (30-11-2026, #1013): «Sí, los dos» |
| 10 | Esperar el giro en H7.3 | **No**: entrada en `t + 1`; el giro como descriptivo | Una decisión menos y sin demora | PENDIENTE |
| 11 | Estadística y criterios | §6.1: serie mensual conjunta, t Newey-West 3 rezagos, + estrés × 1,5, + control, + mitades, + 2 de 3 instrumentos, ≥ 100 operaciones por instrumento | Igual que el programa 5 | PENDIENTE |
| 12 | Conteo previo | **Autorizar** contar eventos y operaciones (sin P/L ni resultados) antes de congelar | No pagar presupuesto por una hipótesis sin muestra (programa 5, punto 16) | APROBADO (30-11-2026, #1013): «Sí, calculá filtro y conteo» |
| 13 | Filtro de borde bruto | **Autorizar** calcular σ_h de 8 velas (§7), IC = 0,05, por hipótesis con los tres instrumentos ponderados por su muestra | La regla lo exige antes de congelar; no usa la señal y no gasta | APROBADO (30-11-2026, #1013): «Sí, calculá filtro y conteo» |
| 14 | Placebo | **Ninguno**: el control sin flujo (§3.5) hace de comparación, sin voto | El placebo del programa 5 ya mostró que el toque solo no rebota; lo nuevo es el flujo | PENDIENTE |
| 15 | Generador y semilla | SplitMix64, semilla **20261125** | La de los programas 4 y 5 | PENDIENTE |

## 13. Decisiones del dueño (30-11-2026)

Multiple choice en la conversación con su agente, registrado por el dueño en #1013 el 30-11-2026. **No congela nada ni paga presupuesto:** el dueño decide congelar después de ver el filtro y el conteo.

| Pregunta | Respuesta del dueño (textual) | Qué fija |
|---|---|---|
| ¿Se calculan el filtro de borde bruto y el conteo previo? | «Sí, calculá filtro y conteo» | Puntos 12 y 13: σ_h de 8 velas con IC = 0,05 fijo y conteo de eventos y operaciones **sin P/L** |
| ¿Qué hipótesis votan? | «H7.3 y H7.1; H7.2 solo descriptiva» | Punto 1: votan H7.3 y H7.1 (si pasan el filtro y el conteo); **H7.2 no vota y no gasta** |
| ¿H7.3 lleva los filtros F7 y F2? | «Sí, los dos» | Punto 9: F7 (volumen ≥ 2 × la mediana de la misma franja de 15 m en las 20 sesiones anteriores) y F2 (sin la semana del vencimiento), además del detector |

Siguen **PENDIENTE** los puntos 2 a 8, 10, 11, 14 y 15.

## 14. Referencias

- #1013 (este pedido), #967 (videos y lecciones 11.5–11.7), #916 y #1009 (detector de absorción y sus valores aprobados), #979 (valores de la lección 11.7).
- `engine/crates/liquidity/src/session_flow.rs`, `absorption.rs`, `profile.rs`; `config/session_flow.toml`; `config/liquidity.toml` `[absorption]`; `config/patterns.toml` `[pivots]`.
- `docs/analysis/2026-11-regla-presupuesto-global.md` (§3, filtro de borde bruto); `registro-de-resultados.md` ("Presupuesto global").
- Pre-registros de los programas 4, 5 y 6.
- Easley, D., López de Prado, M. y O'Hara, M. (2012). *Flow toxicity and liquidity in a high-frequency world*. Review of Financial Studies, 25(5), 1457–1493.
- Chakrabarty, B., Pascual, R. y Shkilko, A. (2015). *Evaluating trade classification algorithms: Bulk volume classification versus the tick rule and the Lee-Ready algorithm*. Journal of Financial Markets, 25, 52–79. (Citado de memoria por el agente: verificar antes de congelar.)
- Grinold, R. C. y Kahn, R. N. (2000). *Active Portfolio Management*, 2.ª ed., McGraw-Hill (IC × σ).
- Newey, W. K. y West, K. D. (1987). Econometrica, 55(3), 703–708.
