# 13.7 Estrategia A: dos velas con cuerpo a favor de la estructura

> **Nivel 13 · Cómo lee el mercado Gianluca Bruni.** Educativo: no es consejo de inversión ni
> promete ganancias. Todo pasa en simulación ([paper trading](../GLOSARIO.md#paper-trading)). Acá
> se muestra cómo aplica sus reglas otra persona. Esas reglas, probadas con nuestro método, **no
> pasaron** (lección 10.7). Marcas: **[dice]** lo dice él; **[inferido]** lo interpretamos
> nosotros; **[decisión]** lo fijamos nosotros al congelar la prueba.

## Objetivo

Reconocer la estrategia «para prop firms» de Bruni (la A): dos velas seguidas con cuerpo grande a
favor de la estructura actual y la periférica, y saber qué dio con nuestro método.

## Paso a paso

1. **Dos velas seguidas a favor** [dice]: del mismo color, en velas de **15 minutos**, cada una con
   un cuerpo de **al menos 60 ticks (15 puntos)** en el NQ. Eligió 60 como un valor que «cuadra»
   con su backtest, no como el óptimo, para no sobreajustar.
2. **Las dos válidas** [dice]: cuerpo más grande que la mecha más larga (la misma vela válida de la
   estructura).
3. **Estructura actual y periférica** [dice]: la última ruptura de zona (actual) y la anterior
   (periférica) tienen que ir del mismo lado que las velas.
4. **Stop y objetivo** [dice]: stop en el extremo opuesto de la **primera** vela; objetivo fijo de
   **1,5 veces el riesgo**. En el video el objetivo queda entre 1,6 y 1,7 R **[inferido]**: parece
   que lo fija en dólares.
5. **Lo que no adoptamos** [dice]: suma tamaño si sale otra vela válida (piramida). Cambia el
   riesgo después de entrar: queda fuera. Él mismo dice que es para empresas de fondeo, con una
   expectativa de 0,12 R, y que con plata propia probablemente no le gana a comprar y mantener.
6. **Ventana** [decisión]: la entrada (apertura de la vela siguiente) dentro de la sesión de
   contado y antes del cierre menos 30 minutos, sin roll ni FOMC ese día.
7. **Qué dio**: H4.1 (literal, 15 puntos) +0,123 % por mes contra comprar y mantener, p 0,171:
   **no pasa**. H4.2 (cuerpo ≥ 0,35 × ATR): −0,397 % por mes, **no pasa**.

*Ejemplo:* dos velas verdes válidas con cuerpos de 16 y 16 puntos, estructura actual y periférica
alcistas, a media sesión. Setup completo: stop en el mínimo de la primera (1003,5), objetivo
1,5 R.

> **Probá antes de seguir:** la primera vela tiene cuerpo 16 y la segunda 14. ¿Hay setup?
>
> <details><summary>Ver la respuesta</summary>
>
> No. Las **dos** necesitan cuerpo de al menos 15 puntos.
>
> </details>

## Interactivo

Con velas reales: verde donde el motor dice que se armó el setup A (en el gráfico aparece el
**stop A**). Funciona sin volumen: esta estrategia no lo usa, así que también existe en el CFD.

## Ejercicio

Dos velas rojas seguidas, válidas, con cuerpos de 18 y 20 puntos. Estructura actual bajista y
periférica alcista. ¿Hay setup de corto?

<details><summary>Ver la solución</summary>

No: la periférica va al revés. Hacen falta las dos (actual y periférica) del lado de las velas.

</details>

## Examen

5 preguntas. Para aprobar hace falta el 90 %.

## Desbloquea

Nada. La lente se abre en la lección 13.8.

## Cifras y fuentes

| Cifra | Valor | Fuente | Prueba |
|---|---|---|---|
| Cuerpo mínimo (puntos) | `15` | `config/research.toml` `program4.body_points` | A |
| Objetivo de la estrategia A (R) | `1.5` | `config/research.toml` `program4.target_r` | A |
| k de H4.2 | `0.35` | `config/research.toml` `program4.body_atr_k` | A |
| 60 ticks en el NQ | `al menos 60 ticks (15 puntos)` | `docs/research/2026-11-gianluca-bruni.md` | C |
| Su expectativa | `0,12 R` | `docs/research/2026-11-gianluca-bruni.md` | C |
| H4.1 | `+0.123 % (p 0.171; DSR 0.032` | `docs/analysis/registro-de-resultados.csv` `R029` | A |
| H4.2 | `-0.397 % (p 0.953` | `docs/analysis/registro-de-resultados.csv` `R030` | A |
