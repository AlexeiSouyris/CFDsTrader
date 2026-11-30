# 13.8 Práctica: juzgá como Bruni y abrí su lente

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Juzgar bien sus condiciones no dice nada de ganar.

## Objetivo

Leer un replay vela por vela como lo haría Bruni: en cada vela, decidir si se cumple cada
condición de la estrategia C, y comparar tu lectura con la del motor.

## Paso a paso

1. **La sesión**: el motor elige un día del período de investigación del US100 (futuros con
   volumen, 15 m). La fecha queda oculta y nunca se ve una vela futura.
2. **En cada vela que quieras juzgar**, elegí el lado (largo o corto) y respondé lo que sepas:
   ¿estructura a favor? ¿área de valor y POC desplazados? ¿ya volvió al área de ayer? ¿cerró más
   allá de la vela anterior y del VAH (VAL) con margen? ¿volumen eficiente? ¿setup completo?
3. **El motor corrige al final** contra la «Lente Bruni»: las mismas condiciones congeladas del
   programa 4, con las mismas velas que veías (la lente no repinta). Lo que el motor no puede decir
   («sin datos» o «todavía no aplica») no cuenta.
4. **Para aprobar**: al menos 8 velas juzgadas y el 90 % de las respuestas bien.
5. **La lente**: al aprobar se abre la **Lente Bruni** del gráfico (Liquidez, US100, 15 m): en
   cada vela cerrada dice qué condición se cumple y marca cuándo se arma un setup. Con el CFD de
   IG (sin volumen) el volumen y el perfil salen «sin datos»; con IBKR (MNQ) o los futuros (NQ),
   con volumen real.

## Interactivo

El examen se rinde en el **replay** (tipo «Bruni»). En una práctica libre del US100 en 15 m podés
prender la lente del motor en la vela del cursor para ver cómo la lee; en el examen, la lente se
ve recién al terminar.

## Ejercicio

En una vela, el motor dice: estructura a favor sí, desplazamiento sí, vuelta al área sí, cierre
sobre la anterior sí, cierre sobre el VAH no, volumen sin datos. ¿Hay setup completo?

<details><summary>Ver la solución</summary>

No: falta el cierre sobre el VAH con margen, y con el volumen «sin datos» tampoco se podría armar.

</details>

## Examen

Examen de replay de Bruni: al menos 8 velas juzgadas y el 90 % de las respuestas que el motor
puede corregir, bien.

## Desbloquea

La **Lente Bruni** del gráfico (`tool.bruni_lens`).

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Velas juzgadas como mínimo | `8` | `config/academy.toml` `replay.judgements_per_exam` | A |
| Para aprobar (%) | `90` | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
| Instrumento de la práctica | `US100` | `config/gateway.toml` | A |
