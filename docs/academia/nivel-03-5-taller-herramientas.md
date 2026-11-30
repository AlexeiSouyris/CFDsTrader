# 3.5 Taller: las herramientas del gráfico

> **Nivel 3 · Velas y timeframes.** Educativo: no es consejo de inversión ni promete ganancias.
> Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los precios de los
> ejemplos son redondos, no cotizaciones.

## Objetivo

Saber **usar cada herramienta del gráfico** antes de necesitarla: moverte por el gráfico, medir,
dibujar una línea horizontal, una línea de tendencia y una zona, borrar, y cambiar de timeframe.

## La idea

Las herramientas están en la **barra de dibujo**, al costado del gráfico (arriba, en pantallas
chicas), en **Gráficos** y en el **Terminal**. Algunas tienen candado hasta que hagas la lección que
las abre: la regla se abre en la 3.3 y el dibujo en la 4.2. Esta lección te muestra cómo se usan
para que, cuando se abran, ya sepas.

**Todo lo que dibujás es visual.** Una línea o una zona no genera señales ni órdenes y el motor no
la usa para nada: es tu cuaderno sobre el gráfico.

**1. Navegar** (la flecha). Arrastrar mueve el gráfico en el tiempo; la rueda del mouse (o
pellizcar en el trackpad) acerca y aleja. Con el foco en el gráfico: ← y → lo mueven, + y −
acercan y alejan, **Fin** vuelve a la última vela e **Inicio** va a la primera. Sobre el eje de
precio, arrastrar en vertical estira la escala y el doble clic la vuelve automática.

**2. Medir** (la regla). Con el botón de regla, o con **Shift + arrastrar** en modo navegar, tirás
una medición de un punto a otro. Cada punto se pega al **cierre** de su vela. La etiqueta dice la
diferencia en **precio**, en **%**, en **velas** y en **tiempo**; verde si sube, rojo si baja. Queda
a la vista hasta un clic o **Esc**. Con el dedo: mantené apretado y arrastrá.

**3. Línea horizontal** (—). Un clic alcanza: la línea queda en ese precio, de punta a punta. Sirve
para marcar un nivel (un soporte, un máximo de ayer).

**4. Línea de tendencia** (/). Arrastrá de un punto a otro: por ejemplo, de un mínimo a un mínimo
más alto.

**5. Rectángulo** (▭). Arrastrá de una esquina a la opuesta: marca una **zona** (un rango de
precios durante un tiempo).

**6. Borrar.** Con **Navegar**, un clic sobre un dibujo lo selecciona; **Supr** (o el botón
«Borrar dibujo») lo borra y **Esc** lo deselecciona. La **papelera** de la barra borra **todos** los
dibujos de ese instrumento.

**7. Cambiar de timeframe.** En Gráficos, cada gráfico tiene su selector (15 m, 1 h, 1 d); también
podés escribir «timeframe 1h» en la búsqueda de comandos (⌘K). Los dibujos se guardan por
instrumento con **hora UTC y precio**, no con píxeles: si dibujás en 15 m y pasás a 1 h, la línea
sigue en el mismo lugar y sigue a las velas al mover o acercar el gráfico.

**Cuatro velas de 15 m forman una de 1 h:** abre en la apertura de la primera, cierra en el cierre de
la cuarta, y su máximo y su mínimo son el más alto y el más bajo de las cuatro.

> **Probá antes de seguir:** dibujaste una línea horizontal en el US500 en 15 m. Abrís el US100.
> ¿Ves la línea?
>
> <details><summary>Ver la respuesta</summary>
>
> No: los dibujos son de cada instrumento. En el US500 sigue estando, en cualquier timeframe.
>
> </details>

## Interactivo

Arriba de este texto, en **Paso a paso**, hay una animación por herramienta: línea horizontal,
línea de tendencia, zona, medición y cambio de timeframe, sobre las mismas 12 velas de ejemplo.
Después, probalas en **Gráficos** (las que ya tengas abiertas).

## Ejercicio

En Gráficos, con el US500 en 15 m: (1) marcá con una línea horizontal el mínimo más bajo que veas;
(2) medí de ese mínimo al último cierre; (3) pasá a 1 h y fijate que la línea sigue en el mismo
precio; (4) seleccioná la línea y borrala.

<details><summary>Ver la solución</summary>

Si la línea se movió al cambiar de timeframe, revisá que sea el mismo instrumento. La medición se
pega a los cierres: si medís "desde el mínimo", el primer punto queda en el cierre de esa vela, no
en su mínimo. Para un precio exacto, mirá el OHLC bajo el cursor.

</details>

## Examen

Preguntas que corrige el motor: qué herramienta usar, cómo medir y borrar, qué pasa con un dibujo
al cambiar de timeframe y cómo se arma una vela de 1 h. Aprobás con el 90 % de respuestas correctas
(el mismo umbral de todas las lecciones).

## Desbloquea

No abre ninguna herramienta: cada una se abre en su lección (la regla en la 3.3, el dibujo en la
4.2).

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Porcentaje de respuestas correctas para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
| La regla se abre en la lección 3.3 | `unlocks = ["tool.replay_practice", "tool.ruler"]` | `config/academy.toml` | A |
| El dibujo se abre en la lección 4.2 | `unlocks = ["tool.drawing"]` | `config/academy.toml` | A |
