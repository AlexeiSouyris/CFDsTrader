# 11.4 Absorción

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Saber qué quiere decir **absorción**, cómo se puede definir de forma **medible** con los datos que
tenemos (el [volumen](../GLOSARIO.md#volumen) de los futuros) y por qué, aun así, es una lectura
con varias explicaciones posibles.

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
Los umbrales **2** y **0,5** son una **propuesta de esta lección, provisoria**: el motor **todavía
no detecta absorciones** (su cálculo está pedido para el motor en Rust en el Issue #916), así que
hoy nadie los probó. Cuando exista, va a marcar la vela recién al **cierre** (nunca la vela en
curso) y no va a cambiar después.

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

> **Probá antes de seguir:** volumen relativo 2,5, rango 0,4 ATR, pero la vela está en el medio de
> la nada, lejos de cualquier nivel. ¿Es absorción con la definición de esta lección?
>
> <details><summary>Ver la respuesta</summary>
>
> No: le falta la tercera condición, estar en un nivel. Es una vela de mucho volumen y poco rango;
> sin el nivel, la lectura "alguien defendió un precio" pierde su base.
>
> </details>

## Interactivo

Arriba de este texto, en **Paso a paso**, hay dos animaciones con velas y volumen de ejemplo: una
**absorción** en un soporte y, para comparar, una vela de **mucho volumen y mucho avance**, que no
lo es.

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

Preguntas que corrige el motor sobre la definición, el volumen relativo, los datos que hacen falta
y lo que la absorción no dice. Aprobás con el 90 % de respuestas correctas (el mismo umbral de todas las lecciones).

## Desbloquea

No abre ninguna herramienta: el motor todavía no detecta absorciones.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Velas de la mediana del volumen (la misma ventana que la barrida) | 20 (`20`) | `config/liquidity.toml` `sweep_volume.median_bars` | A |
| Velas del ATR | 14 (`14`) | `config/patterns.toml` `candles.atr_period` | A |
| IG no da volumen ni libro | `IG no da volumen ni libro` | `docs/academia/nivel-11-1-flujo-de-ordenes.md` | A |
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
