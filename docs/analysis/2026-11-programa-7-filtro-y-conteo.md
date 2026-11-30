# Programa 7: filtro de borde bruto y conteo previo (sin resultados)

> Issue #1013. Corrido por un agente de IA (Claude Code) el **30-11-2026 a las 18:36 UTC**, con la autorización del dueño del mismo día (citada en #1013): «Sí, calculá filtro y conteo». Pre-registro (borrador): [`2026-11-programa-7-niveles-flujo-preregistro.md`](2026-11-programa-7-niveles-flujo-preregistro.md), §7, §8 y puntos 12 y 13.
>
> **No se calculó ningún P/L, ningún retorno de la regla ni ningún resultado.** De cada operación posible solo se miró la apertura de `t + 1`, para saber si existe (stop del lado correcto y a no más de 2 ATR, §3.5), y su duración **máxima** para F6, sin mirar precios después de la entrada. **No se congeló nada y no se pagó presupuesto** (`W` sigue en 4,7500 %). El fuera de muestra no se cargó: la consulta pide velas con inicio antes del 01-11-2025 y el programa se frena si llega una posterior.

Nada de esto es una recomendación de operar.

## Resumen simple

- **Filtro de borde bruto: no pasa ninguna.** Con IC = 0,05 (fijo, sin cita), el borde bruto esperado queda entre **0,67 y 1,43 veces el costo**, lejos de las **2 veces** que pide la regla. En US500 queda en un tercio del umbral.
- **Conteo:** H7.1 tiene **449 a 478 operaciones** por índice y H7.2 **214 a 238**: las dos superan el mínimo de 100. **H7.3 tiene 0** en los tres índices: el detector de absorción casi no se dispara en las velas de 15 m de la sesión (entre 3 y 6 en 13 años por índice), y F7 saca esas pocas.
- **Qué queda:** según la regla, **H7.1 y H7.2 quedan «descartadas por el filtro»** y **H7.3 «sin muestra»**. Ninguna se congela ni paga. Decidirlo y cerrar el programa le toca al dueño.

## 1. Cómo se calculó

- **Datos:** velas de 15 m de `futures_candles` (`source = 'databento'`, ES, NQ e YM, con `contract_id` y volumen real) desde el 01-01-2011 hasta antes del 01-11-2025. Conexión con `default_transaction_read_only=on`. Unas 345.000 velas por índice.
- **Código:** el ejemplo nuevo `engine/crates/backtest/examples/programa_7_conteo.rs`, que llama a las funciones del motor sin copiar definiciones: `session_levels`, `session_flow` y `absorptions` (`cfds-liquidity`), `confirmed_pivots` (`cfds-patterns`) y `wilder_atr`. Los valores salen de `config/session_flow.toml`, `config/liquidity.toml` `[absorption]` y `config/patterns.toml`. Lo propio del programa (seis niveles, F1 a F7, la regla de §3.5) son las constantes del borrador, sin congelar.
- **Comando:**

```text
DATABASE_URL=...?options=-c%20default_transaction_read_only%3Don \
cargo run --release -p cfds-backtest --example programa_7_conteo -- US500   # y US100, US30
```

- **Ventana de cálculo de cada día:** de la apertura de la sesión anterior al cierre del día, con el ATR de toda la serie (H7.1 y H7.2). En H7.3 el detector calcula su propio ATR dentro de esa ventana, unas 100 velas: la diferencia con el ATR de toda la serie es menor al 0,1 %.

## 2. Filtro de borde bruto (§7 del borrador)

**σ_h** = desvío estándar muestral del cambio del cierre en 8 velas de 15 m (2 horas), con la vela inicial y la final dentro de la misma sesión y del mismo contrato y la inicial desde el 01-02-2013. Es un dato descriptivo: **no usa ninguna señal**. Las ventanas se superponen (una por vela).

| Instrumento | n | σ_h (puntos) | σ_h 2013-02 → 2020 | σ_h 2021 → 2025-10 | Mediana del cierre | C (§3.6) | Umbral 40 × C | σ_h ÷ umbral | E_bruto = 0,05 × σ_h | E_bruto ÷ C (pide ≥ 2) |
|---|---|---|---|---|---|---|---|---|---|---|
| US500 (ES) | 56.394 | **14,825** | 9,582 | 20,708 | 2.887,25 | 1,10 | 44,0 | 0,337 | 0,741 | **0,67** |
| US100 (NQ) | 56.394 | **60,546** | 32,124 | 89,262 | 7.636,75 | 2,12 | 84,8 | 0,714 | 3,027 | **1,43** |
| US30 (YM) | 56.438 | **110,128** | 83,334 | 143,544 | 25.936 | 4,64 | 185,6 | 0,593 | 5,506 | **1,19** |

**Por hipótesis** (§7.6: σ_h y C promediados con el peso de las operaciones de cada índice en §3):

| Hipótesis | Operaciones (peso) | σ_h ponderado | E_bruto | C ponderado | E_bruto ÷ C | ¿Pasa? |
|---|---|---|---|---|---|---|
| H7.1 | 449 / 478 / 477 | 62,77 | 3,14 | 2,650 | **1,18** | **No** (pide ≥ 2) |
| H7.2 (no vota) | 214 / 230 / 238 | 63,50 | 3,18 | 2,679 | **1,19** | **No** |
| H7.3 | 0 / 0 / 0 | — | — | — | — | Sin muestra (§3) |

- **Por índice tampoco pasa ninguno.** El más cerca es US100, con 1,43 veces el costo.
- **Ojo con las mitades:** en 2021–2025 el σ_h de US100 (89,3) supera su umbral (84,8). La regla toma el período entero, fijado antes de calcular, y elegir una mitad porque da mejor está prohibido (§7.7). Se informa solo porque explica por qué US100 queda más cerca: los costos de hoy, en puntos fijos, pesan mucho más sobre los precios bajos de 2013–2020.
- **El aviso del borrador se confirma** (§7.5): con volatilidades públicas se esperaba entre un tercio y tres cuartos del umbral, y salió entre 0,34 y 0,71.

## 3. Conteo previo (§8 del borrador)

Operaciones = eventos que pasan F1 a F6 y para los que la regla de §3.5 abre una operación. F6 usa la duración **máxima** de cada operación (8 velas o el cierre de la sesión), así que el número es una **cota inferior**: si una operación termina antes por stop u objetivo, podría entrar otra.

### H7.1 Nivel + agotamiento del delta estimado

| | US500 | US100 | US30 |
|---|---|---|---|
| Eventos en la sesión (desde 2011) | 608 | 662 | 645 |
| F3 (señal desde 02-2013) | 532 | 589 | 571 |
| F5 (el primero por nivel y sesión) | 486 | 535 | 537 |
| Sacados por F4 (entrada después de 30 min antes del cierre) | 27 | 39 | 37 |
| Sacados por el stop (lado equivocado o > 2 ATR) | 0 | 1 | 0 |
| Sacados por F6 | 10 | 17 | 23 |
| **Operaciones** | **449** | **478** | **477** |
| 2013-02 → 2020 / 2021 → 2025-10 | 257 / 192 | 280 / 198 | 274 / 203 |
| Largos / cortos | 173 / 276 | 180 / 298 | 215 / 262 |

Por año, entre 23 y 49 por índice. F1 (vencimiento) no sacó ninguna. Pasa el mínimo de 100 por índice: **1.404 en total**, en la parte media de la estimación del borrador (150 a 600 por índice).

### H7.2 Divergencia del delta estimado con P2 en un nivel (solo descriptiva)

| | US500 | US100 | US30 |
|---|---|---|---|
| Eventos en la sesión (desde 2011) | 507 | 539 | 558 |
| F3 | 453 | 474 | 487 |
| F5 (la primera por lado y sesión) | 439 | 454 | 475 |
| Sacados por F4 | 101 | 93 | 113 |
| Sacados por el stop (> 2 ATR: la confirmación llega 45 min tarde) | 124 | 129 | 123 |
| Sacados por F6 | 0 | 2 | 1 |
| **Operaciones** | **214** | **230** | **238** |
| 2013-02 → 2020 / 2021 → 2025-10 | 129 / 85 | 138 / 92 | 153 / 85 |
| Largos / cortos | 127 / 87 | 130 / 100 | 140 / 98 |

Por año, entre 8 y 30 por índice: **682 en total**, debajo de la estimación del borrador (300 a 1.200 por índice). Más de un cuarto de los eventos se pierde porque, cuando se confirma el pivote, el stop ya quedó a más de 2 ATR. Es la demora que el borrador marcaba como debilidad (§9).

### H7.3 Absorción en un nivel (con F2 y F7)

| | US500 | US100 | US30 |
|---|---|---|---|
| Velas de la sesión en el período | 81.604 | 81.603 | 81.677 |
| Con volumen relativo ≥ 2 (condición 1 del detector) | 34.221 (42 %) | 32.840 (40 %) | 30.968 (38 %) |
| Con rango ≤ 0,5 ATR (condición 2) | 1.529 (1,9 %) | 1.899 (2,3 %) | 2.040 (2,5 %) |
| Con las dos | 38 | 34 | 21 |
| **Absorciones del motor en uno de los seis niveles** | **5** | **6** | **3** |
| Sacadas por soporte y resistencia a la vez | 0 | 1 | 0 |
| Sacadas por F2 (semana del vencimiento) | 0 | 0 | 0 |
| Sacadas por F7 (volumen de la misma franja) | 5 | 5 | 3 |
| **Operaciones** | **0** | **0** | **0** |

- **Lo que muestra el conteo:** el sesgo del volumen de la apertura que anticipaba el borrador es real. Alrededor del **40 %** de las velas de la sesión tiene volumen relativo ≥ 2, porque la mediana de las 20 velas anteriores mezcla las velas de la noche. Pero el problema de fondo es otro: **mucho volumen y poco rango casi nunca van juntos** en velas de 15 m de la sesión (entre 21 y 38 velas en 13 años por índice, contra las 30 a 300 operaciones estimadas). Con el nivel quedan entre 3 y 6, y F7 saca todas.
- **Con los valores aprobados del detector** (`[absorption]`, #1009), H7.3 no tiene muestra en 15 m. Cambiar esos valores, el timeframe o sacar F7 para "conseguir" eventos sería ajustar después de mirar: si el dueño lo quiere, es una hipótesis nueva, con su propio pre-registro.

## 4. Qué queda y qué tiene que decidir el dueño

| Hipótesis | Filtro de borde bruto | Conteo | Estado según la regla |
|---|---|---|---|
| H7.1 | **No pasa** (1,18 × C; pide 2) | 1.404 operaciones (pasa el mínimo) | **Descartada por el filtro.** No se congela ni paga |
| H7.2 | **No pasa** (1,19 × C) | 682 operaciones | Descartada por el filtro (además era solo descriptiva) |
| H7.3 | No se puede calcular (sin operaciones) | **0 operaciones** | **Sin muestra.** No se congela ni paga |

- **Presupuesto:** sin cambios. `W = 4,7500 %`. No hay fila en el libro.
- **Registro de resultados:** sin fila nueva. El filtro de borde bruto «no gasta presupuesto y no es una prueba» (regla del presupuesto global §3.1) y se anota en el pre-registro o en el Issue. El conteo tampoco es una prueba (como el conteo del programa 5 §7, que no agregó fila). Sumar una fila además cambiaría la cuenta del N del Sharpe deflactado que verifica el CI.
- **Lo que decide el dueño:**
  1. **Cerrar el programa 7** con H7.1 y H7.2 «descartadas por el filtro» y H7.3 «sin muestra» (recomendado: es lo que dice la regla y no cuesta nada).
  2. O, si quiere otra cosa, abrir **una hipótesis nueva** con su propio pre-registro: por ejemplo, un horizonte más largo o costos de futuros. Pero cambiar el horizonte o los costos ahora que se vio σ_h está prohibido por §7.7 dentro de este programa.
- **Lo que no cambia:** la Academia sigue con las lecciones 11.4 a 11.7 tal como están. Que estas ideas no pasen el filtro no vuelve falsas las definiciones: dice que, con los costos del CFD, en 2 horas no hay espacio para un borde de este tamaño.
