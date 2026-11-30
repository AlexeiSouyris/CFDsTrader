# 13.5 El volumen «eficiente»

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Saber qué llama Bruni volumen «eficiente», cómo lo medimos y por qué con el CFD de IG no se puede
saber.

## Paso a paso

1. **La idea** [dice]: «menos esfuerzo, más resultado». Si la vela del disparador rompe con
   **menos** volumen, para él el movimiento es «eficiente».
2. **Su regla** [dice]: el volumen de la vela es **menor que el de la anterior**, **o** menor que
   **su media de 20 velas**. En su ejemplo acepta una vela con volumen en subida pero debajo de la
   media.
3. **Lo que no aclara** [inferido]: habla de «MA 20» y también de «EMA», sin decir cuál. Nosotros
   congelamos la **media simple** de las 20 velas anteriores.
4. **Cuándo no se puede saber** [decisión]: hacen falta las 21 velas **seguidas** y del mismo
   contrato. Cruzando la pausa diaria del mercado o un vencimiento, la lente dice «sin datos».
5. **Volumen real**: solo los futuros (NQ, MNQ) traen volumen. El CFD de IG **no**: ahí esta
   condición siempre sale «sin datos», y el setup completo no se puede armar.

*Ejemplo:* las 20 velas anteriores promedian 1.000 contratos; la anterior tuvo 900. Una vela con
950: no es menor que la anterior, pero sí que la media → **eficiente**. Con 1.100: ninguna de las
dos → **no**.

> **Probá antes de seguir:** ¿una vela con **más** volumen que la anterior puede ser eficiente?
>
> <details><summary>Ver la respuesta</summary>
>
> Sí, si su volumen queda debajo de la media de las 20 anteriores. Alcanza con una de las dos.
>
> </details>

## Interactivo

Con velas reales de los futuros (con volumen): verde donde el motor dice que el volumen es
eficiente, rojo donde no y gris donde no se puede saber (por ejemplo, después de la pausa diaria).

## Ejercicio

Media de 20 = 500, anterior = 400. ¿Es eficiente una vela con 450? ¿Y con 520?

<details><summary>Ver la solución</summary>

450: sí (menor que la media, aunque mayor que la anterior). 520: no (mayor que las dos).

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Media del volumen (velas) | `20` | `config/research.toml` `program4_c.volume_sma` | A |
| Su frase | `menos esfuerzo, más resultado` | `docs/research/2026-11-gianluca-bruni.md` | C |
| MA o EMA, sin aclarar | `Habla de "MA 20" y también de "EMA"` | `docs/research/2026-11-gianluca-bruni.md` | C |
