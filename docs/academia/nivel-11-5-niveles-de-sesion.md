# 11.5 Niveles de sesión

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Saber definir de forma **exacta** (en UTC, con el horario de la sesión) cinco niveles que se usan
mucho en el intradía: el **rango de apertura** (ORB), el **initial balance**, el **máximo y mínimo
overnight**, el **máximo y mínimo del día anterior** y el **área de valor del día anterior**, y saber
desde cuándo existe cada uno.

## La idea

**1. La sesión.** Todo se mide con la sesión de contado de la bolsa de `config/sessions.toml`: para
US500, US100 y US30, la de Nueva York, de **09:30 a 16:00** hora de Nueva York. En UTC eso es
14:30–21:00 en invierno y 13:30–20:00 en verano: el motor usa la zona horaria y el cambio de horario
se resuelve solo. La **sesión anterior** es la del último día hábil con sesión (salta fines de
semana y feriados). Las velas son las de 15 minutos de los futuros, que operan casi todo el día.

**2. Las definiciones** (las calcula el motor en Rust, `cfds_liquidity::session_flow`):

| Nivel | Definición | Existe desde |
|---|---|---|
| **ORB** (rango de apertura) | Máximo y mínimo de los primeros **30** minutos de la sesión (2 velas de 15 m, las mismas de la familia C que probamos) | 09:30 + 30 min |
| **IB** (initial balance) | Máximo y mínimo de los primeros **60** minutos (la definición clásica del Market Profile) | 09:30 + 60 min |
| **Overnight** (ON) | Máximo y mínimo de las velas entre el **cierre de la sesión anterior** y la apertura de hoy | la apertura |
| **Día anterior** (PD) | Máximo y mínimo de la sesión anterior | el cierre anterior |
| **Área de valor PD** | POC, VAH y VAL del perfil de volumen de la sesión anterior, con la regla de la lección 11.2 (70 %) | el cierre anterior |

**3. Desde cuándo existe cada uno.** Un nivel existe recién cuando **cerró la última vela** de su
ventana. El ORB de hoy no existe a las 09:45: a esa hora solo cerró la primera de sus dos velas. Usar
el ORB antes de las 10:00 sería **mirar el futuro** (lección 9.1). Por eso las velas que forman un
nivel no "lo tocan": cuando cerraron, el nivel todavía no estaba.

**4. Datos que faltan, huecos y horario de verano.**

- **Falta una vela:** si falta una vela del ORB, del IB o de la sesión anterior, ese nivel **no
  sale**: no se inventa. El overnight usa las velas que haya (el futuro tiene una pausa diaria y
  el fin de semana); sin ninguna, no hay.
- **Hueco de apertura:** si hoy abre lejos del cierre anterior, la primera vela igual es parte del
  ORB y del IB: el hueco queda adentro del rango.
- **Feriado:** el día anterior de un jueves después de un miércoles feriado es el martes.
- **Horario de verano:** el lunes después del cambio, la apertura en UTC se corre una hora; el
  overnight del fin de semana va del viernes (horario de invierno) al lunes (de verano).
- **Sin volumen** (velas del CFD de IG): hay máximos y mínimos, pero **no** área de valor.

*Ejemplo:* martes de invierno. Las dos primeras velas de 15 m tienen máximos 1.820 y 1.815 y mínimos
1.795 y 1.790: ORB = 1.820 / 1.790, y existe desde las 15:00 UTC (10:00 de Nueva York).

> **Probá antes de seguir:** son las 09:50 de Nueva York. ¿Ya existe el IB de hoy?
>
> <details><summary>Ver la respuesta</summary>
>
> No: el IB necesita los primeros 60 minutos, hasta las 10:30. A las 09:50 solo existe lo del día
> anterior y el overnight (y todavía tampoco el ORB, que existe desde las 10:00).
>
> </details>

## Evidencia

**Ninguno de estos niveles está probado como ventaja en esta app.** Lo único que probamos con uno
de ellos fue la ruptura del rango de apertura (familia C, ronda 1, fila R014 del registro): perdió
en promedio −0,504 % por mes en US500, US100 y US30 de 2013 a 2025, y **no pasó**. Que un precio "respete" un nivel en un gráfico elegido no es
evidencia: hace falta una hipótesis pre-registrada, con el presupuesto global de error (lección
10.2). Si alguien quiere probar alguno, va por ese camino.

## Interactivo

Arriba de este texto, en **Interactivo**, hay un **día real** de los futuros (sorteado solo del
período de investigación, nunca del fuera de muestra): con **Siguiente vela** avanzás de a una vela
cerrada y ves aparecer cada nivel recién cuando cierra su ventana. Con **Otro día** sale otro.
Todo lo calcula el motor; la pantalla solo lo dibuja.

## Ejercicio

Sesión de verano (abre 13:30 UTC). Velas de 15 m de la apertura: máximos 5.012, 5.020, 5.018 y 5.009;
mínimos 4.998, 5.003, 5.001 y 4.990. ¿Cuánto valen el ORB y el IB, y desde qué hora UTC existe cada
uno?

<details><summary>Ver la solución</summary>

ORB: las dos primeras velas, máximo 5.020 y mínimo 4.998; existe desde las 14:00 UTC. IB: las
cuatro, máximo 5.020 y mínimo 4.990; existe desde las 14:30 UTC.

</details>

## Examen

Preguntas que corrige el motor sobre las definiciones, desde cuándo existe cada nivel, los datos
que faltan y el horario de verano. Aprobás con el 90 % de respuestas correctas (el mismo umbral de
todas las lecciones).

## Desbloquea

No abre ninguna herramienta: los niveles de sesión son solo informativos.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Apertura de la sesión de Nueva York (hora local) | 09:30 (`09:30`) | `config/sessions.toml` `sessions.XNYS.open` | A |
| Cierre de la sesión de Nueva York (hora local) | 16:00 (`16:00`) | `config/sessions.toml` `sessions.XNYS.close` | A |
| Minutos del rango de apertura | 30 (`30`) | `config/session_flow.toml` `session_levels.opening_range_minutes` | A |
| Velas de 15 m del rango de la familia C | 2 (`2`) | `config/research.toml` `orb.range_candles` | A |
| Ruptura del rango de apertura (familia C): retorno medio por mes | −0,504 % (`-0.504`) | `docs/analysis/registro-de-resultados.csv` `R014` | A |
| Minutos del initial balance | 60 (`60`) | `config/session_flow.toml` `session_levels.initial_balance_minutes` | A |
| Área de valor | 70 % (`0.7`) | `config/session_flow.toml` `session_levels.value_area` | A |
| Sin una vela, el nivel no sale | `Un nivel sin sus velas no sale.` | `engine/crates/liquidity/src/session_flow.rs` | A |
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
