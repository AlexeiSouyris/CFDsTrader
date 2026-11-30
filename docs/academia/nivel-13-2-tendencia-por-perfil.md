# 13.2 La tendencia: el perfil de hoy contra el de ayer

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Decir si, para Bruni, el mercado está «en tendencia alcista» o «bajista» comparando el área de
valor y el POC de hoy (en desarrollo) con los de ayer, y saber por qué se suma la estructura.

## Paso a paso

1. **Su regla** [dice]: si el área de valor y el POC de la sesión **actual, en desarrollo,**
   quedan **por encima** de los de la sesión anterior, el mercado está «en tendencia alcista». Al
   revés, bajista. En la pizarra dibuja dos perfiles, el de hoy más arriba.
2. **Cómo lo medimos** [decisión]: para largos, el **POC y el VAL** de hoy tienen que estar
   estrictamente por encima de los de ayer; para cortos, el **POC y el VAH** de hoy por debajo.
   «El área de valor más arriba» se lee con el borde que la «empuja» (el de abajo, en largos).
3. **Cambia vela a vela**: como el perfil de hoy se va armando, el desplazamiento puede aparecer y
   desaparecer durante el día. La lente lo dice en cada vela cerrada.
4. **Además, la estructura** [dice]: solo opera a favor de la **estructura actual**: la dirección
   de la última ruptura de una zona (un tramo con al menos 3 velas válidas del color contrario, roto
   por un cierre de cuerpo). Vela válida = cuerpo más grande que la mecha más larga.
5. **No es una predicción**: es una descripción de dónde se operó hoy contra ayer. Que eso
   anticipe algo es lo que había que probar (y la regla completa no pasó, H4.3).

*Ejemplo:* ayer POC 20.000 y VAL 19.960. Hoy, a las 11:00, POC 20.030 y VAL 19.990. Para un
largo, **se cumple** (los dos más arriba). Si a las 12:00 el VAL de hoy baja a 19.950, ya **no**.

> **Probá antes de seguir:** hoy el POC está más arriba que ayer, pero el VAL de hoy está más
> abajo que el de ayer. ¿Se cumple el desplazamiento para un largo?
>
> <details><summary>Ver la respuesta</summary>
>
> No. Con la definición congelada hacen falta los dos: POC y VAL de hoy por encima de los de ayer.
>
> </details>

## Interactivo

Con velas reales del período de investigación: el fondo de cada vela se pinta **verde** si el
motor dice que se cumple el desplazamiento, **rojo** si no y **gris** si no hay perfil. Cambiá de
lado (largos o cortos) y mirá cómo cambia en el mismo día.

## Ejercicio

Ayer: POC 100, VAH 110, VAL 90. Hoy: POC 95, VAH 105, VAL 85. ¿Hay desplazamiento para largos?
¿Y para cortos?

<details><summary>Ver la solución</summary>

Largos: no (POC y VAL de hoy están más abajo). Cortos: sí (POC 95 < 100 y VAH 105 < 110).

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Velas válidas del color contrario en una zona | `3` | `config/research.toml` `program4.min_valid_in_zone` | A |
| Área de valor del 70 % | `0.7` | `config/research.toml` `program4_c.value_area` | A |
| Su regla de tendencia | `quedan por encima de los de la sesión anterior` | `docs/research/2026-11-gianluca-bruni.md` | C |
| POC y VAL en largos (definición congelada) | `POC y VAL en desarrollo de d > los de d − 1` | `engine/crates/backtest/src/research/program4_c.rs` | A |
