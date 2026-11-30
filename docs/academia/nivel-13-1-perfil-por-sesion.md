# 13.1 El perfil de volumen de cada sesión

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Ubicar, en un día real, el perfil de volumen de la sesión de **ayer** (cerrado) y el de **hoy**
(que se va armando), con sus tres líneas: POC, VAH y VAL. Es la base de todo lo que sigue.

## Paso a paso

1. **Un solo gráfico, de 15 minutos, en el futuro del Nasdaq (NQ)** [dice]. Nosotros usamos el
   mismo futuro (US100) con sus velas de 15 m.
2. **Un perfil por sesión** [dice]: cuánto volumen se operó a cada precio en esa sesión. El
   precio con más volumen es el **POC**; la franja con el 70 % del volumen alrededor del POC es el
   **área de valor**, con su borde de arriba (**VAH**) y el de abajo (**VAL**). Lo viste en la 11.2.
3. **Qué es «una sesión»** [inferido, decisión]: en su gráfico cada perfil empieza a medianoche
   de Italia, que en octubre son las 18:00 de Nueva York. Por eso usamos el **día del CME**: de las
   18:00 hora de Nueva York del día hábil anterior a las 17:00 del día.
4. **Ayer está cerrado, hoy se arma de a poco** [decisión]: en cada vela de hoy, el motor usa solo
   las barras de 1 minuto que **ya pasaron**. El perfil de hoy cambia vela a vela; el de ayer no.
   Así no se mira el futuro.
5. **Volumen real o nada**: el perfil sale de las barras de 1 minuto **con volumen** de los
   futuros (NQ de Databento o MNQ de IBKR). El CFD de IG no trae volumen, así que ahí el perfil
   **no existe** y la lente dice «sin datos».

*Ejemplo:* ayer, POC 20.000, VAH 20.040 y VAL 19.960. Hoy, a media mañana, el perfil en desarrollo
tiene POC 20.060. Son dos perfiles distintos: comparar uno con el otro es la lección 13.2.

> **Probá antes de seguir:** ¿por qué el perfil de hoy, a las 10:00 de Nueva York, no puede usar
> las barras de las 11:00?
>
> <details><summary>Ver la respuesta</summary>
>
> Porque a las 10:00 todavía no existen: usarlas sería mirar el futuro. El motor arma el perfil
> en desarrollo solo con las barras que empezaron antes del cierre de la vela.
>
> </details>

## Interactivo

Con velas reales: el motor elige un día del período de investigación
(US100, futuros, 15 m; la fecha queda oculta) y dibuja el **VAH, el POC y el VAL de ayer** y el
**POC de hoy** a medida que avanzan las velas. «Reproducir» avanza una vela por segundo.

## Ejercicio

Un perfil tiene 1.000 contratos. Del casillero de 20.000 al de 20.040 se juntaron 700. ¿Qué
precio es el VAH y cuál el VAL, si esos casilleros son el área de valor?

<details><summary>Ver la solución</summary>

El área de valor tiene el 70 % del volumen (700 de 1.000). Su borde de arriba (VAH) es el techo
del casillero más alto (20.040 más su ancho) y el de abajo (VAL), el piso del más bajo (20.000).

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Área de valor del 70 % | `0.7` | `config/research.toml` `program4_c.value_area` | A |
| Sesión del perfil desde las 18:00 | `18:00` | `config/research.toml` `program4_c.profile_session_start` | A |
| Sesión del perfil hasta las 17:00 | `17:00` | `config/research.toml` `program4_c.profile_session_end` | A |
| Hora de Nueva York | `America/New_York` | `config/research.toml` `program4_c.timezone` | A |
| Un solo marco de 15 minutos | `Un solo marco de tiempo: 15 minutos` | `docs/research/2026-11-bruni-video-iqcapital-pizarra.md` | C |
| Perfil por sesión que usa él | `Session Volume Profile HD` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Perfil desde la medianoche de Italia | `a medianoche de Italia` | `docs/research/2026-11-bruni-video-imre-gams-graficos.md` | C |
