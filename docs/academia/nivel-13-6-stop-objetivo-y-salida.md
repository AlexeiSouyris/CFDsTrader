# 13.6 Stop, objetivo 1:2 y salida en el máximo de la estructura

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Armar la operación completa de la estrategia C (stop, objetivo y reentradas), ver qué dio con
nuestro método y entender su riesgo variable sin adoptarlo.

## Paso a paso

1. **Stop** [dice]: justo en el **mínimo de la vela del disparador** (en cortos, su máximo).
2. **Objetivo** [dice]: fijo en **2 veces el riesgo**. Dice que probó de 1:1 a 1:5 y que 1:2 dio
   la mejor expectativa (un número elegido mirando resultados: es un riesgo de sobreajuste).
3. **Salida en el máximo de la estructura** [dice]: si el precio llega antes al máximo de la
   estructura (lección 13.3), cierra todo ahí aunque no haya llegado a 2 R. En la prueba el
   objetivo es **el más cercano** entre 2 R y ese máximo [decisión].
4. **Reentradas** [dice]: después de la primera, toma otras con las mismas condiciones de vela y
   volumen, **sin** pedir otra vez el cruce del VAH, hasta que el precio toca el máximo de la
   estructura. Sin primera operación no hay reentradas.
5. **Entrada** [decisión]: él entra al cierre de la vela; nosotros, en la **apertura de la vela
   siguiente**, con spread, comisión, slippage y financiación (nunca en cero).
6. **Su riesgo variable** [dice]: según él, la mitad de lo que gana en competencia viene del
   tamaño: **de 0,5 % a 4 % por operación**, con una fracción de Kelly según cinco preguntas
   (régimen, racha, frescura, volumen, sesión de Nueva York). **No lo adoptamos**: el proyecto
   arriesga **1 % fijo** por operación. Con 4 %, 8 pérdidas seguidas se llevan más del 25 % de la
   cuenta (lección 10.7).
7. **Qué dio** (H4.3, US100, 2013–2025, reglas congeladas): 128 señales y solo 85 operaciones;
   pierde antes y después de costos, 38,8 % de aciertos; **no pasa**.

*Ejemplo:* entrada 114, stop 108,5 (riesgo 5,5). 2 R = 125. Si el máximo de la estructura es 130,
el objetivo es 125; si es 120, el objetivo es **120** (el más cercano).

> **Probá antes de seguir:** ¿por qué el tamaño variable no puede convertir una regla sin
> ventaja en una con ventaja?
>
> <details><summary>Ver la respuesta</summary>
>
> El tamaño no cambia si una operación gana o pierde: cambia cuánto pesa cada una. Sin ventaja
> por operación, arriesgar más en algunas solo agranda las rachas (lección 8).
>
> </details>

## Interactivo

Con velas reales: verde donde el motor dice que se armó el **setup completo** de la estrategia C.
Cuando pasa, el gráfico dibuja el **stop** y el **extremo** de la estructura (el tope del
objetivo). «Hasta que se cumpla» avanza vela a vela hasta encontrar uno (puede tardar: en casi 13
años hubo 128 señales).

## Ejercicio

Largo: entrada 200, stop 196, máximo de la estructura 205. ¿Dónde queda el objetivo?

<details><summary>Ver la solución</summary>

2 R = 200 + 2 × 4 = 208. El máximo de la estructura (205) está más cerca: objetivo **205**.

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Objetivo de la estrategia C (R) | `2` | `config/research.toml` `program4_c.target_r` | A |
| Riesgo del proyecto por operación (%) | `1` | `config/risk.toml` `limits.risk_per_trade_pct` | A |
| Probó objetivos de 1:1 a 1:5 | `probó de 1:1 a 1:5` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Su riesgo variable | `de 0,5 % a 4 % por operación con una fracción de Kelly` | `docs/research/2026-11-gianluca-bruni.md` | C |
| H4.3: señales | `128 señales` | `docs/analysis/2026-11-programa-4-h43-resultados.md` | A |
| H4.3: aciertos | `38,8 %` | `docs/analysis/2026-11-programa-4-h43-resultados.md` | A |
| H4.3: no pasa | `-0.162 %` | `docs/analysis/registro-de-resultados.csv` `R033` | A |
