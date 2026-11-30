# 11.4 Absorción

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Saber qué quiere decir **absorción**, cómo se puede definir de forma **medible** con los datos que
tenemos (el [volumen](../GLOSARIO.md#volumen) de los futuros) y con los que **no** tenemos (los
trades grandes uno por uno), y por qué, aun así, es una lectura con varias explicaciones posibles.

## La idea

**1. Qué se quiere decir.** En el lenguaje del flujo de órdenes (lección 11.1), hay **absorción**
cuando muchas órdenes **de mercado** chocan contra órdenes **límite** que las aguantan: se opera
mucho, pero el precio casi no se mueve. Por ejemplo, en un soporte llegan muchas ventas y alguien
con órdenes límite de compra las va comprando todas: mucho esfuerzo, poco resultado.

**2. Lo que haría falta para verlo de verdad.** Cada operación con su lado (el delta) y el libro de
órdenes. **No los tenemos** (lección 11.1): ni delta, ni libro, ni *footprint*. El CFD de IG no
trae volumen. Lo único que hay es el volumen por vela de los **futuros** (Databento): cuánto se
operó, no quién agredió.

**3. Una definición medible con lo que hay** (versión «esfuerzo contra resultado»). Una vela
**cerrada** de futuros es una **absorción** si cumple las tres:

1. **Mucho volumen:** volumen relativo = volumen de la vela ÷ mediana del volumen de las **20**
   velas cerradas anteriores, **≥ 2**.
2. **Poco avance:** rango (H − L) **≤ 0,5 ×** [ATR](../GLOSARIO.md#atr)(14).
3. **En un nivel:** el mínimo toca un soporte (o el máximo una resistencia) del motor, con su
   tolerancia (lección 4.2).

Las 20 velas son la misma ventana que usa el motor para el volumen de la barrida (lección 5.2).
Los umbrales **2** y **0,5** los **aprobó el dueño el 30-11-2026** (#1009) como valores de esta
lección; nadie los probó como ventaja. El motor ya la calcula (Issue #916): en
**Liquidez**, con velas de 15 m de **futuros**, la capa **«Absorción aproximada»** (se abre al
aprobar esta lección) marca la vela recién al **cierre** (nunca la vela en curso), y la marca no
cambia después. Los niveles son los del motor: el mapa de liquidez, los niveles de sesión
(lección 11.5) y los soportes y resistencias de pivotes confirmados. Además muestra, como
**contexto** y no como condición, si en las 3 velas siguientes el precio cerró más allá del otro
extremo de la vela (giro) o del propio (el nivel no aguantó). Con el CFD de IG dice «sin datos»:
no hay volumen.

*Ejemplo:* mediana del volumen de las 20 velas anteriores: 1.000 contratos. Una vela que toca el
soporte de 5.980 tiene 3.200 contratos (volumen relativo 3,2) y un rango de 5 puntos con un ATR de
14 (0,36 ATR): cumple las tres.

**4. Por qué no es una certeza.** La misma vela tiene varias lecturas posibles:

- compradores con órdenes límite que aguantaron las ventas (la absorción "de libro");
- vendedores que cerraron cortos y compradores que abrieron largos, en partes parecidas;
- una noticia o un vencimiento que subió el volumen de todo el mercado a esa hora;
- un horario de mucho volumen (la apertura del contado) donde "mucho" es lo normal.

Sin delta ni libro no se puede saber cuál fue. Y no conocemos estudios revisados que muestren que
esta lectura dé ventaja por sí sola; tampoco la probamos: no hay ninguna fila del registro de
resultados sobre absorción.

**5. Lo contrario: mucho volumen con mucho avance.** Si el volumen es alto **y** la vela es grande
(por ejemplo, cuerpo ≥ 1,5 ATR), no es absorción: es una vela de **desplazamiento** (lección 11.1).

**6. El criterio de los trades grandes («burbujas»).** En las plataformas de *footprint* cada
operación grande se dibuja como una burbuja. La idea: lo normal es que mucho tamaño mueva el precio;
si varias compras grandes pegan en el mismo máximo y el precio **no avanza**, alguien con órdenes
límite las está absorbiendo, y si después el precio gira, esa absorción se confirma. La burbuja que
importa no es la más grande: es la grande que no movió el precio. Definida de forma medible
(**propuesta provisoria de esta lección, sin probar**; los números son para futuros como el del
S&P 500, con tick de 0,25):

1. **Trades grandes:** en una ventana de **60 segundos**, al menos **3** operaciones de **≥ 50
   contratos** cada una, todas del mismo lado agresor (compras en un máximo, ventas en un mínimo).
2. **Mismo precio:** todas a un precio P **± 1 tick**.
3. **Sin avance:** durante la ventana, el precio no opera más de **1 tick** más allá de P en la
   dirección de los agresores.
4. **Confirmación:** en los **5 minutos** siguientes, el precio opera **8 ticks** en contra de los
   agresores (P − 8 ticks si eran compras) **antes** de operar 2 ticks más allá de P. La absorción
   existe recién en ese momento: nunca en las burbujas mismas (sería mirar el futuro).

Lo contrario: una compra grande y el precio sube varios ticks en el momento: eso es **empuje**, no
absorción.

**7. Qué datos hacen falta y cuáles tenemos.** El criterio de las burbujas necesita **cada
operación** de la bolsa con su hora exacta, precio, tamaño y lado del agresor (*tick by tick*). **No
lo tenemos:** de los futuros solo hay velas de 1 minuto con su volumen total (Databento, lección
11.1), y el CFD de IG no trae volumen. Con barras no se ven trades individuales: tres trades de 100
y trescientos de 1 dan la misma barra. Por eso, con lo que hay, la única versión posible es la de
la sección 3 (volumen relativo, rango y nivel), que es una **aproximación desde barras**: la
que calcula el motor (Issue #916). Sumar trades uno por uno sería un dato nuevo
(con su costo y su ADR, CLAUDE.md §6): no se hace sin que lo decida el dueño.

> **Probá antes de seguir:** volumen relativo 2,5, rango 0,4 ATR, pero la vela está en el medio de
> la nada, lejos de cualquier nivel. ¿Es absorción con la definición de esta lección?
>
> <details><summary>Ver la respuesta</summary>
>
> No: le falta la tercera condición, estar en un nivel. Es una vela de mucho volumen y poco rango;
> sin el nivel, la lectura "alguien defendió un precio" pierde su base.
>
> </details>

## Evidencia

**La absorción no está probada como ventaja en esta app**, en ninguna de sus dos versiones: no hay
ninguna fila del registro de resultados sobre ella, y la de trades grandes ni siquiera se puede
medir con nuestros datos. Lo que muestran los videos son ejemplos elegidos. Si alguien la quiere
probar, va como hipótesis pre-registrada, con el presupuesto global de error (lección 10.2).

## Interactivo

Arriba de este texto, en **Paso a paso**, hay cuatro animaciones. Dos con velas y volumen de
ejemplo: una **absorción** en un soporte y, para comparar, una vela de **mucho volumen y mucho
avance**, que no lo es. Y dos con **datos sintéticos**, rotulados así, del criterio de los trades
grandes: burbujas que no mueven el precio (y su confirmación) y una que sí lo mueve.

## Ejercicio

Velas de futuros con mediana de volumen 1.200 y ATR 16. ¿Cuál cumple la definición, si todas tocan
un soporte del motor?

| Vela | Volumen | Rango |
|---|---|---|
| A | 3.000 | 6 |
| B | 1.500 | 4 |
| C | 3.600 | 30 |

<details><summary>Ver la solución</summary>

A: volumen relativo 2,5 (≥ 2) y rango 6 ≤ 0,5 × 16 = 8: **cumple**. B: volumen relativo 1,25: no
es mucho volumen. C: volumen relativo 3, pero rango 30 > 8: mucho avance, no es absorción.

</details>

## Examen

Preguntas que corrige el motor sobre la definición, el volumen relativo, el criterio de los trades
grandes, los datos que hacen falta y lo que la absorción no dice. Aprobás con el 90 % de respuestas correctas (el mismo umbral de todas las lecciones).

## Desbloquea

Abre la capa **«Absorción aproximada»** de Liquidez (15 m, solo con futuros): la definición de la
sección 3 calculada por el motor, con los valores que aprobó el dueño. La de trades grandes no existe: sin
trades uno por uno el motor no la puede buscar.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Velas de la mediana del volumen (la misma ventana que la barrida) | 20 (`20`) | `config/liquidity.toml` `sweep_volume.median_bars` | A |
| Velas del ATR | 14 (`14`) | `config/patterns.toml` `candles.atr_period` | A |
| Velas de la mediana del detector del motor (aprobado por el dueño, #1009) | 20 (`20`) | `config/liquidity.toml` `absorption.median_bars` | A |
| Volumen relativo mínimo del detector (aprobado por el dueño, #1009) | 2 (`2`) | `config/liquidity.toml` `absorption.min_relative_volume` | A |
| Rango máximo del detector, en ATR (aprobado por el dueño, #1009) | 0,5 (`0.5`) | `config/liquidity.toml` `absorption.max_range_atr` | A |
| Velas del ATR del detector | 14 (`14`) | `config/liquidity.toml` `absorption.atr_period` | A |
| Tolerancia del toque del detector, en ATR (aprobado por el dueño, #1009) | 0,1 (`0.1`) | `config/liquidity.toml` `absorption.touch_tolerance_atr` | A |
| Velas del giro (contexto, aprobado por el dueño, #1009) | 3 (`3`) | `config/liquidity.toml` `absorption.confirm_bars` | A |
| IG no da volumen ni libro | `IG no da volumen ni libro` | `docs/academia/nivel-11-1-flujo-de-ordenes.md` | A |
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
