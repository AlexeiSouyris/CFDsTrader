# 11.7 Nivel = dónde, flujo = qué

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Combinar lo de las lecciones 11.4 a 11.6 en un orden fijo y medible: primero el **nivel** (dónde
mirar), después el **flujo estimado** (qué pasa cuando el precio llega), sin mirar el futuro, y
saber por qué el resultado sigue siendo una lectura y no una señal probada.

## La idea

**1. Una zona ancha no dice dónde.** Una zona de 20 puntos marcada "a ojo" deja demasiado lugar: el
precio puede girar en cualquier parte, o atravesarla. Los niveles de la lección 11.5 son **precios
exactos** con una definición: el máximo del día anterior, el mínimo overnight, el VAH del día
anterior, el ORB, el initial balance.

**2. El nivel dice dónde; el flujo, qué.** El orden es siempre el mismo:

1. **Antes:** con las velas cerradas, la lista de niveles que **ya existen** (lección 11.5).
2. **El toque:** una vela **cerrada** toca un nivel si el nivel queda entre su mínimo y su máximo,
   con una tolerancia de **0,1 × ATR(14)**. El nivel tiene que existir **antes** de que empiece la
   vela.
3. **El flujo en el toque** (todo con el delta **estimado** de la lección 11.6):
   - **Agotamiento de vendedores** en un soporte: las últimas **3** velas tienen delta estimado
     negativo, cada una más chica que la anterior en valor absoluto, y la vela del toque cierra en
     el nivel o arriba. **Agotamiento de compradores:** el espejo en una resistencia.
   - **Divergencia**, si se confirma (lección 11.6): máximo más alto con acumulado más bajo
     (bajista) o el espejo (alcista), marcada en la vela que confirma el pivote.
4. **Después:** nada de esto dice qué va a hacer el precio. Es una **descripción** objetiva de lo
   que pasó hasta esa vela.

Los umbrales (tolerancia 0,1 ATR y 3 velas) los **aprobó el dueño el 30-11-2026** (#979) como valores de esta lección, en
`config/session_flow.toml`; el motor los usa para marcar toques, agotamientos y divergencias. Son
educativos: no son una estrategia probada.

*Ejemplo:* el mínimo del día anterior es 1.796. Tres velas seguidas bajan hacia él con delta
estimado −800, −500 y −200; la tercera tiene mínimo 1.795 y cierra en 1.796,6. Toca el nivel, cierra
arriba y las ventas estimadas se achican: **agotamiento de vendedores** en el mínimo del día
anterior, con la definición de la lección.

**3. Lo que decían los videos, y lo que no sabemos.** Los videos que motivaron esta lección muestran
ejemplos elegidos (uno es publicidad de una herramienta y sus gráficos dicen "ILLUSTRATION") y
cifras de puntos ganados que **no están verificadas**. Un ejemplo que salió bien no dice cuántas
veces salió mal (lección 9.2). Y el delta que usamos es **estimado**: con velas no se sabe quién
agredió (lección 11.6).

> **Probá antes de seguir:** el precio toca el máximo del día anterior (una resistencia) y las tres
> últimas velas tienen delta estimado +900, +600 y +300; la vela del toque cierra abajo del nivel.
> ¿Qué marca el motor?
>
> <details><summary>Ver la respuesta</summary>
>
> Agotamiento de **compradores**: deltas positivos cada vez más chicos, en una resistencia, con el
> cierre en el nivel o abajo.
>
> </details>

## Evidencia

**Ninguna combinación de nivel y flujo está probada en esta app.** No hay ninguna fila del registro
de resultados sobre agotamiento o divergencia en niveles de sesión, y la única regla con uno de
estos niveles que probamos (la ruptura del rango de apertura, R014) no pasó. Cada idea de esta
lección, si alguien la quiere usar, va primero como **hipótesis pre-registrada** en el programa de
investigación, con el presupuesto global de error y el filtro de borde bruto (lecciones 10.1 y
10.2), y la congela el dueño.

## Interactivo

Arriba de este texto, en **Interactivo**, hay un ejercicio de replay sobre un **día real** de los
futuros (sorteado solo del período de investigación, como el replay de los exámenes): avanzás vela
por vela o hasta el próximo toque y, en cada toque, elegís **qué nivel tocó** y **qué dice el flujo
estimado** (agotamiento o no, divergencia o no). Después el motor te muestra su respuesta, con los
deltas estimados de las últimas velas. Es práctica: no se guarda ni da nota (el examen, abajo, es lo
mismo pero calificado). En **Paso a paso** hay además una animación con velas de ejemplo: el nivel
primero, el flujo después.

## Ejercicio

Velas cerradas de 15 m en un mínimo overnight de 5.000 (ATR 8, tolerancia 0,8). ¿En cuál hay
agotamiento de vendedores con la definición de la lección?

| Caso | Mínimo de la vela del toque | Cierre | Delta estimado de las 3 últimas velas |
|---|---|---|---|
| A | 4.999,5 | 5.002 | −700, −400, −150 |
| B | 4.999,5 | 4.997 | −700, −400, −150 |
| C | 4.999,5 | 5.003 | −300, −500, −200 |

<details><summary>Ver la solución</summary>

A: toca (4.999,5 ≤ 5.000), cierra arriba y las ventas se achican: **sí**. B: cierra abajo del nivel:
no hace de soporte. C: −500 es más grande que −300: las ventas no se achican en cada vela.

</details>

## Examen

**Examen de replay de nivel y flujo.** El motor sortea un **día real** de los futuros (velas de
15 m, solo del período de investigación, con la fecha oculta hasta el final) que tenga al menos
**3 toques** marcados por él. Ves la sesión anterior y la noche; después avanzás por la sesión del
día y el cursor **se para en cada toque**: ahí elegís **qué nivel tocó** (de los que ya existían al
empezar la vela) y juzgás **agotamiento** (de vendedores, de compradores o ninguno) y
**divergencia** (bajista, alcista o ninguna), con el delta estimado de cada vela a la vista. No
podés seguir sin contestar, y nada te dice si acertaste hasta terminar.

Al terminar, el motor califica contra **sus propias marcas**, calculadas con las mismas velas que
viste: un toque acierta si el nivel está entre los que tocó la vela y agotamiento y divergencia son
los del motor; un toque sin respuesta no acierta. Aprobás si viste al menos 3 toques y acertaste el
90 % (el mismo umbral de todas las lecciones). Cada intento queda guardado.

## Desbloquea

No abre ninguna herramienta: nivel y flujo son solo informativos.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Tolerancia del toque, en ATR | 0,1 (`0.1`) | `config/session_flow.toml` `flow.touch_tolerance_atr` | A |
| Velas del agotamiento | 3 (`3`) | `config/session_flow.toml` `flow.exhaustion_bars` | A |
| Velas del ATR | 14 (`14`) | `config/patterns.toml` `candles.atr_period` | A |
| Velas de confirmación de un pivote (N) | 3 (`3`) | `config/patterns.toml` `pivots.strength` | A |
| Ruptura del rango de apertura (familia C): retorno medio por mes | −0,504 % (`-0.504`) | `docs/analysis/registro-de-resultados.csv` `R014` | A |
| Toques del motor como mínimo en el examen (aprobado por el dueño) | 3 (`3`) | `config/academy.toml` `replay.flow_touches_per_exam` | A |
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
