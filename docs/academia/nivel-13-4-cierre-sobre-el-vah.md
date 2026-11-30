# 13.4 El disparador: cierre sobre la vela anterior y sobre el VAH, con margen

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Reconocer el disparador de la estrategia C: en **la misma vela**, el cuerpo cierra más allá de la
vela anterior **y** más allá del borde del área de valor de ayer, las dos cosas con un margen.

## Paso a paso

1. **Cierre sobre la vela anterior** [dice]: el **cuerpo** (el cierre, no la mecha) termina por
   encima de la mecha más alta de la vela anterior. Él lo llama «engulfing», pero no es el patrón
   clásico: el tamaño de la vela no importa.
2. **Cierre sobre el VAH de ayer** [dice]: los largos se toman siempre con una ruptura por encima
   del **VAH**; en cortos, por debajo del **VAL**.
3. **El margen** [dice + inferido]: dice «0,6 para forex y 6 para el Nasdaq», medido con la regla
   de TradingView; en su ejemplo descarta márgenes de 3 y 5 y acepta 24. **[inferido]** Por cómo
   mide (en ticks), lo más probable es que sean **6 ticks = 1,5 puntos**, no 6 puntos. Es lo que
   congelamos: m = 1,5 puntos para los dos cierres.
4. **Primera operación de la secuencia** [decisión]: la primera tiene que ser la vela que **cruza**
   el borde: la anterior todavía no había cerrado sobre VAH + m. Las reentradas (13.6) no lo piden.
5. **Ventana y días** [decisión]: la entrada (la vela siguiente) tiene que caer en la sesión de
   contado y antes del cierre menos 30 minutos, y el día no puede tener FOMC, IPC, empleo ni roll.
   Él dice que no opera con un dato fuerte **durante** el disparador; nosotros sacamos el día entero.

*Ejemplo:* vela anterior con máximo 112, VAH de ayer 110, m = 1,5. Una vela que cierra en 114
cumple las dos (114 ≥ 113,5 y 114 ≥ 111,5). Si cierra en 113,25, cumple la del VAH pero **no** la
de la vela anterior.

> **Probá antes de seguir:** la mecha de la vela pasa los dos niveles, pero el cuerpo cierra
> debajo. ¿Hay disparador?
>
> <details><summary>Ver la respuesta</summary>
>
> No. Cuenta el **cierre** del cuerpo, nunca la mecha.
>
> </details>

## Interactivo

Con velas reales: verde donde el motor dice que la vela cerró más allá del VAH (VAL en cortos)
con el margen. En la lista ves también el cierre contra la vela anterior: las dos tienen que
estar en «sí» en la misma vela.

## Ejercicio

m = 1,5. VAL de ayer 130. Vela anterior con mínimo 128. Una vela cierra en 126. ¿Es disparador de
un corto (sin mirar el volumen)?

<details><summary>Ver la solución</summary>

Sí: 126 ≤ 128 − 1,5 = 126,5 y 126 ≤ 130 − 1,5 = 128,5. Las dos condiciones, en la misma vela.

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Margen congelado m (puntos) | `1.5` | `config/research.toml` `program4_c.trigger_margin_points` | A |
| Tick del NQ | `0.25` | `config/research.toml` `program4_c.tick` | A |
| Lo que dice del margen | `0,6 para forex y 6 para el Nasdaq` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Lectura inferida: 6 ticks | `6 ticks` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Última entrada antes del cierre (minutos) | `30` | `config/research.toml` `program4.last_entry_minutes_before_close` | A |
