# 11.8 Fade de la desviación VWAP

> **Nivel 11 · Avanzado, con advertencias.** Educativo: no es consejo de inversión ni promete
> ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Los números
> de los ejemplos son redondos, de práctica: no son cotizaciones ni resultados.

## Objetivo

Armar con un orden fijo de cuatro pasos (**régimen, ubicación, confirmación y objetivo**) la idea
de «ir en contra» (*fade*) de un precio que se alejó mucho del
[VWAP](../GLOSARIO.md#vwap) de la sesión, saber qué parte de esa idea tiene respaldo académico y
cuál no, y qué datos nos faltan para usarla en serio.

## La idea

En redes de trading circula una receta que junta el VWAP con el flujo de opciones: cuando los
creadores de mercado están **largos en gamma**, el precio que se estira lejos del VWAP tiende a
volver. Acá la escribimos con palabras propias y con una definición medible; los ejemplos que se
muestran en esos videos son **elegidos**: no son evidencia.

**1. El VWAP de sesión y sus bandas.** El motor ya lo calcula (Issue #1087): el precio típico de
cada vela, (máximo + mínimo + cierre) ÷ 3, promediado con el volumen como peso desde la **apertura
de la sesión** (09:30 de Nueva York para los índices de EE. UU.). Alrededor va la desviación
estándar σ, también ponderada por volumen, y las bandas **VWAP ± 1σ, ± 2σ y ± 3σ**. Usa solo velas
**cerradas**: el valor de una vela no cambia después. Sin volumen no hay VWAP: el CFD de IG no
trae volumen, así que la capa solo se dibuja con las velas de los **futuros** («sin volumen: VWAP
no disponible» en las de IG).

*Ejemplo:* dos velas con precio típico 6.000 (volumen 1.000) y 6.010 (volumen 3.000): VWAP =
(6.000 × 1.000 + 6.010 × 3.000) ÷ 4.000 = **6.007,5**.

**2. El checklist, en orden.** Si falla un paso, no se sigue al siguiente.

| Paso | Pregunta | Qué haría falta para responderla |
|---|---|---|
| **Régimen** | ¿Los dealers están largos en gamma (lección 11.3)? | Una estimación de la GEX del día: **no la tenemos** |
| **Ubicación** | ¿El precio está en la banda de **2σ o más** y además sobre un **nivel** (de gamma o de delta, o al menos uno de sesión, lección 11.5)? | El VWAP y sus bandas (sí) y un nivel (los de sesión sí; los de opciones, no) |
| **Confirmación** | ¿Hubo **absorción** en ese extremo y después agresión del lado contrario (lección 11.4)? | Cada operación con su lado (*footprint*): **no lo tenemos**; solo la aproximación desde velas |
| **Objetivo** | ¿Dónde se toma la ganancia y dónde se corta? | Objetivo: el **VWAP**. Stop: más allá del extremo de la absorción |

**3. Por qué la gamma positiva podría ayudar a volver.** Un dealer **largo en gamma** que se cubre
en delta **vende** cuando el precio sube y **compra** cuando baja (lección 11.3): su cobertura va en
contra del movimiento y lo frena. Lo que dice la evidencia:

- Ni, Pearson, Poteshman y White (2021, *Review of Financial Studies* 34(4)) encuentran una relación
  **negativa** entre la gamma neta de quienes se cubren en delta y la volatilidad de las acciones:
  con más gamma positiva, menos volatilidad y menos movimientos grandes.
- Baltussen, Da, Lammers y Martens (2021, *Journal of Financial Economics* 142(1)) muestran que la
  última media hora sigue al resto del día en más de 60 futuros, y que ese impulso es mucho más
  fuerte los días de gamma **negativa** y **desaparece** los de gamma positiva.
- Barbon y Buraschi (documento de trabajo, lección 11.3) encuentran reversión intradía con gamma
  positiva, con una gamma **aproximada**.

Ojo con lo que **no** dicen: ninguno prueba que «en la banda de 2σ, con gamma positiva, el precio
vuelve al VWAP». Hablan de volatilidad y de impulso del día entero, no de esta receta. Y la única
hipótesis de gamma que probamos con nuestros datos (la de Baltussen) dio cero antes de costos y
negativa con los costos del CFD (R026 y R017, lección 11.3).

**4. Una definición medible de la ubicación.** Para practicarla con lo que hay, en una vela
**cerrada** *t* de la sesión:

- **fade corto:** el máximo de *t* llega a **VWAP + 2σ** (o más arriba) y *t* toca un nivel de
  sesión (lección 11.5);
- **fade largo:** el mínimo de *t* llega a **VWAP − 2σ** (o más abajo) y *t* toca un nivel de
  sesión;
- **objetivo:** el VWAP al cierre de *t*. El VWAP se mueve: el objetivo se revisa vela a vela,
  siempre con velas cerradas.

El nivel de sesión **reemplaza** al nivel de gamma, que no tenemos: es una práctica de la
ubicación, no la receta completa.

> **Probá antes de seguir:** el precio está en VWAP + 2,4σ, justo sobre el máximo del día anterior,
> pero no sabés el régimen de gamma. ¿Qué pasos del checklist se cumplen?
>
> <details><summary>Ver la respuesta</summary>
>
> Solo la ubicación (banda de 2σ o más, más un nivel). El régimen es desconocido y sin él el
> checklist se corta en el primer paso: no hay setup completo. Además falta la confirmación.
>
> </details>

**5. Límites honestos.**

- **Los ejemplos elegidos no son evidencia.** Un video muestra los días en que salió bien; nadie
  muestra los que el precio siguió de largo hasta la banda de 3σ.
- **Faltan datos:** la GEX del día y los trades uno por uno (*tick by tick*). Sumarlos es un dato
  nuevo con su costo y su ADR (CLAUDE.md §6); la propuesta de Cboe para la GEX está en el ADR 0026,
  sin aprobar.
- **Es una probabilidad, no una promesa:** aun con los cuatro pasos, el precio puede no volver.
- No está probada como ventaja en esta app: no hay ninguna fila del registro de resultados sobre
  ella. Si alguien la quiere probar, va como hipótesis pre-registrada (lección 10.2).

## Interactivo

Arriba de este texto, un **paso a paso animado** con los cuatro pasos (Régimen → Ubicación →
Confirmación → Objetivo) sobre un dibujo de ejemplo con el VWAP y sus bandas. Cada paso dice qué
dato hace falta y lleva a su lección (11.3 para el régimen, 11.4 para la absorción). La capa real
del VWAP está en **Liquidez → Herramientas → «VWAP de sesión y bandas»**, con las velas de futuros.

## Ejercicio

VWAP 6.000 y σ 10 al cierre de cada vela. Todas tocan un nivel de sesión. ¿Cuál cumple la
ubicación del fade y de qué lado?

| Vela | Máximo | Mínimo |
|---|---|---|
| A | 6.022 | 6.008 |
| B | 6.015 | 6.001 |
| C | 5.990 | 5.975 |

<details><summary>Ver la solución</summary>

A: el máximo 6.022 ≥ 6.000 + 2 × 10 = 6.020: **fade corto**, objetivo 6.000. B: llega a 1,5σ: no
alcanza. C: el mínimo 5.975 ≤ 6.000 − 20 = 5.980: **fade largo**, objetivo 6.000.

</details>

## Examen

Examen de **replay** que califica el motor: un día real de sesión de los futuros (velas de 15 m),
sorteado solo **antes del fuera de muestra**, con el VWAP, sus bandas y los niveles de sesión
calculados con las velas que ya se vieron. Avanzás vela a vela y, cuando la vela del cursor ya
cerró y te parece un setup, la marcás: **de qué lado** (fade corto o largo) y **dónde queda el
objetivo** (el VWAP). Una marca vale si esa vela cumple la definición de la sección 4 de ese lado y
el objetivo queda a menos de **0,25 ATR** del VWAP de esa vela. La nota es aciertos ÷ (setups del
motor + marcas en velas que no lo eran): marcar todo no sirve. Aprobás con al menos **2** setups
del motor vistos y la nota al 90 %. La banda (2σ), la tolerancia y la cantidad de setups son
**provisorias, a confirmar por el dueño**. La fecha real se ve recién al terminar.

## Desbloquea

Abre la capa **«VWAP de sesión y bandas»** de los gráficos (Herramientas): el VWAP de sesión del
motor con sus bandas de ±1, 2 y 3 σ. Solo se dibuja con velas que traen volumen (futuros).

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Bandas del VWAP, en σ | `bands = ["1", "2", "3"]` | `config/vwap.toml` | A |
| Velas de la sesión antes del primer valor | 2 (`2`) | `config/vwap.toml` `vwap.min_bars` | A |
| Apertura de la sesión de Nueva York (ancla del VWAP) | 09:30 (`09:30`) | `config/sessions.toml` `sessions.XNYS.open` | A |
| Precio típico del VWAP | `(H + L + C) / 3` | `contracts/session_vwap.v1.schema.json` | A |
| Gamma neta y volatilidad: relación negativa (Ni, Pearson, Poteshman y White, RFS 2021; verificado el 01-12-2026) | negativa | [doi 10.1093/rfs/hhaa082](https://doi.org/10.1093/rfs/hhaa082) | A |
| Impulso intradía fuerte con gamma negativa, ausente con positiva (Baltussen, Da, Lammers y Martens, JFE 2021; verificado el 01-12-2026) | más de 60 futuros, 1974–2020 | [doi 10.1016/j.jfineco.2021.04.029](https://doi.org/10.1016/j.jfineco.2021.04.029) | A |
| Última media hora antes de costos | `-0.010 / -0.013 / -0.031 R (t -0.83 / -1.19 / -2.62)` | `docs/analysis/registro-de-resultados.csv` `R026` | A |
| Última media hora con costos | `-2.0 % (t -11.0` | `docs/analysis/registro-de-resultados.csv` `R017` | A |
| Banda del setup en el examen, en σ (provisorio, a confirmar por el dueño) | 2 (`2`) | `config/academy.toml` `replay.vwap_band_sigma` | A |
| Tolerancia del objetivo en el examen, en ATR (provisorio, a confirmar por el dueño) | 0,25 (`0.25`) | `config/academy.toml` `replay.vwap_target_tolerance_atr` | A |
| Setups del motor como mínimo en el examen (provisorio, a confirmar por el dueño) | 2 (`2`) | `config/academy.toml` `replay.vwap_setups_per_exam` | A |
| Meses fuera de muestra que el examen nunca usa | 12 (`12`) | `config/data_split.toml` `out_of_sample.months` | A |
| Nota mínima para aprobar (decisión del dueño del 30-11-2026, #947) | 90 % (`90`) | `config/academy.toml` `thresholds.quiz_pass_pct` | A |
