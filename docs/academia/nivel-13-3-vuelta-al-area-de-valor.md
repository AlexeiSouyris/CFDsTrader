# 13.3 La espera: vuelta al área de valor de ayer

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Reconocer la **espera** de Bruni: con tendencia a favor, el precio tiene que **volver** al área de
valor de ayer sin perforar el mínimo de la estructura. Recién ahí se busca el disparador.

## Paso a paso

1. **La vuelta** [dice]: hay que esperar que el precio vuelva al **área de valor de la sesión
   anterior**. Alcanza con **tocarla**, aunque sea con una mecha; no hace falta cerrar adentro.
2. **Cómo lo medimos** [decisión]: en un largo, una vela cuyo **mínimo** quede en o debajo del VAH
   de ayer (en un corto, cuyo **máximo** quede en o arriba del VAL). Tiene que venir **después de
   la última ruptura** de la estructura de ese lado y cuenta desde la vela siguiente.
3. **El mínimo de la estructura** [dice]: desde la ruptura se busca hacia atrás la **vela bajista
   válida más cercana**; su mínimo es el piso. Si el precio lo **perfora**, el setup queda anulado:
   según él, lo que viene después tiene expectativa negativa.
4. **El máximo de la estructura** [decisión]: el máximo más alto entre la ruptura y la vela
   anterior a la vuelta. Es el tope del objetivo y el fin de las reentradas (lección 13.6).
5. **Una sesión por vez** [decisión]: la espera se reinicia en cada sesión nueva; una vuelta de
   ayer no sirve para hoy.

*Ejemplo:* ruptura alcista a las 13:00 (la bajista válida anterior tiene mínimo 95), máximo 130 a
las 13:30, y a las 14:45 una vela con mínimo 108 toca el VAH de ayer (110). Desde las 15:00 la
vuelta cuenta, mientras el precio no baje de 95.

> **Probá antes de seguir:** el precio tocó el VAH de ayer **antes** de la ruptura de la
> estructura. ¿Cuenta como vuelta?
>
> <details><summary>Ver la respuesta</summary>
>
> No. La vuelta tiene que venir después de la última ruptura de ese lado: el máximo de la
> estructura se mide entre la ruptura y la vuelta.
>
> </details>

## Interactivo

Con velas reales: verde donde el motor dice que ya hubo una vuelta al área de valor de ayer
(después de la ruptura), rojo donde no. Mirá también, en la lista, si el extremo de la estructura
sigue sin perforar.

## Ejercicio

VAH de ayer 110. Tres velas después de la ruptura: mínimos 112, 111 y 109,5. ¿En cuál hay vuelta?

<details><summary>Ver la solución</summary>

En la tercera: su mínimo (109,5) queda debajo del VAH (110). Las dos primeras no lo tocan.

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Alcanza con tocarla | `alcanza con que la toque` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Mínimo de la estructura | `vela bajista válida más cercana` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Vuelta medida con el mínimo | `vuelta al área (mínimo ≤ VAH(d − 1)) antes de t` | `engine/crates/backtest/src/research/program4_c.rs` | A |
| Velas válidas del color contrario en una zona | `3` | `config/research.toml` `program4.min_valid_in_zone` | A |
| Área de valor del 70 % | `0.7` | `config/research.toml` `program4_c.value_area` | A |
