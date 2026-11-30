# 11.6 Delta estimado y divergencia

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Saber por qué el **delta real** necesita el lado de cada operación, cómo se **estima** desde una
vela, cuánto se puede equivocar esa estimación, y cómo definir una **divergencia** entre precio y
delta con pivotes **confirmados**, sin mirar el futuro.

## La idea

**1. El delta real.** Lección 11.1: delta = contratos comprados por agresores − contratos vendidos
por agresores. Hace falta **cada operación con su lado**. El "delta acumulado" suma el delta de
cada vela desde el inicio de la sesión.

**2. Por qué nuestros CFD no tienen volumen real.** Un CFD de IG no se opera en una bolsa: el
contrato es con el bróker. No hay una cinta pública de operaciones ni un libro central de donde
sacar el lado de cada operación, y en nuestros datos las velas de IG vienen **sin volumen**. Lo que
sí tenemos es el volumen por vela de los **futuros** del mismo índice (Databento): cuánto se operó,
no quién agredió. Es un dato del futuro, no del CFD.

**3. La estimación desde la vela.** Sin el lado de cada operación, el motor reparte el volumen de
la vela según **dónde cerró** dentro de su rango (es el multiplicador de la línea de acumulación y
distribución de Chaikin):

delta estimado = V × (2C − H − L) ÷ (H − L)

Si cierra en el máximo, todo el volumen cuenta como comprador (+V); en el mínimo, todo vendedor
(−V); en el medio, 0. Si la vela no tuvo rango, 0. Sin volumen, no hay. El acumulado suma el delta
estimado desde la apertura de la sesión (lección 11.5); fuera de la sesión no hay.

*Ejemplo:* V = 1.000, H = 10, L = 0, C = 2,5 → 1.000 × (5 − 10) ÷ 10 = **−500**.

**4. Cuánto se equivoca.** No lo podemos medir acá: para medir el error hace falta el delta real, y
no lo tenemos. Lo que sí se puede decir:

- **El error puede ser enorme.** Dos velas con la misma apertura, máximo, mínimo, cierre y volumen
  dan el **mismo** delta estimado, aunque en una hayan dominado los compradores agresores y en la
  otra los vendedores. El estimado va de −V a +V y el real también: en el peor caso se equivoca en
  **2 × V** (el signo al revés y todo el volumen).
- **Los estudios dicen lo mismo.** Clasificar operaciones o volumen sin el lado tiene errores aun
  con datos de cada operación (Lee y Ready, 1991). Con barras de volumen, Easley, López de Prado y
  O'Hara (2012) propusieron una clasificación "a granel" y Chakrabarty, Pascual y Shkilko (2015)
  encontraron que se equivoca más que reglas que miran cada operación. La nuestra es todavía más
  simple: usa solo la vela.

O sea: el delta estimado es una **descripción de la vela** (dónde cerró, con cuánto volumen), no
de quién agredió. Se rotula siempre como **estimado**.

**5. Divergencia, con pivotes confirmados.** La idea de los videos: el precio hace un máximo más
alto y el delta no. Definida de forma medible (la calcula el motor):

- Pivotes con la regla de la lección 4.1 (**N = 3** velas de cada lado): un pivote se **confirma**
  N velas después y recién ahí existe.
- **Divergencia bajista** en la vela t: t confirma un pivote alto P2, el pivote alto anterior P1
  es de la misma sesión, **máximo(P2) > máximo(P1)** y **acumulado(P2) < acumulado(P1)** (el
  acumulado al cierre de cada vela pivote).
- **Divergencia alcista:** el espejo con pivotes bajos (mínimo más bajo, acumulado más alto).
- La marca va en la **vela de confirmación** (t = P2 + N), nunca en P2: en P2 todavía no se sabe
  que es un pivote.

*Ejemplo:* P1 = máximo 1.810 con acumulado +2.300; P2 = máximo 1.812 con acumulado −1.900; N = 3.
Divergencia bajista, marcada 3 velas después de P2.

> **Probá antes de seguir:** P2 hace un máximo más alto que P1 y su acumulado también es más alto.
> ¿Hay divergencia?
>
> <details><summary>Ver la respuesta</summary>
>
> No: precio y acumulado subieron juntos. La divergencia bajista pide un máximo más alto con un
> acumulado **más bajo**.
>
> </details>

## Evidencia

**No está probado que el delta estimado ni sus divergencias den ventaja en esta app**: no hay
ninguna fila del registro de resultados sobre ellos. Las capturas de los videos que motivaron esta
lección dicen "ILLUSTRATION" y sus cifras no están verificadas. Si alguien quiere probarlo, va como
hipótesis pre-registrada, con el presupuesto global de error (lección 10.2).

## Interactivo

Arriba de este texto, en **Paso a paso**, hay dos animaciones con velas y volúmenes de ejemplo: cómo
se estima el delta de una vela (y por qué dos velas iguales pueden tener deltas reales opuestos) y
una divergencia bajista que se marca recién cuando el segundo pivote se confirma.

## Ejercicio

Tres velas de 15 m de futuros (V en contratos). Calculá el delta estimado de cada una y el
acumulado.

| Vela | H | L | C | V |
|---|---|---|---|---|
| 1 | 20 | 10 | 18 | 1.000 |
| 2 | 22 | 18 | 20 | 800 |
| 3 | 21 | 15 | 15 | 500 |

<details><summary>Ver la solución</summary>

1: 1.000 × (36 − 30) ÷ 10 = **+600**. 2: 800 × (40 − 40) ÷ 4 = **0**. 3: 500 × (30 − 36) ÷ 6 =
**−500**. Acumulado: 600, 600 y **100**.

</details>

## Examen

Preguntas que corrige el motor sobre el delta real, la fórmula del estimado, su error, el volumen de
los CFD y la divergencia con pivotes confirmados. Aprobás con el 90 % de respuestas correctas (el
mismo umbral de todas las lecciones).

## Desbloquea

No abre ninguna herramienta: el delta estimado es solo informativo.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Fórmula del delta estimado | `V × (2C − H − L) ÷ (H − L)` | `engine/crates/liquidity/src/session_flow.rs` | A |
| Velas de confirmación de un pivote (N) | 3 (`3`) | `config/patterns.toml` `pivots.strength` | A |
| IG no da volumen ni libro | `IG no da volumen ni libro` | `docs/academia/nivel-11-1-flujo-de-ordenes.md` | A |
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
