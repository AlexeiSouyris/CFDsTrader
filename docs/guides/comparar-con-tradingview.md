# Comparar nuestros indicadores con TradingView (#945)

Esta guía responde con números la pregunta del checklist de PR: «¿Los indicadores coinciden con una plataforma de referencia?». El dueño exporta **a mano** un CSV de TradingView. La herramienta `tv_compare` del motor lo compara vela por vela con lo que calcula el motor (SMA, EMA y ATR) y escribe un informe.

No hay scraping ni automatización de la web de TradingView: el archivo lo baja una persona, con su cuenta.

> **El CSV no se commitea nunca.** Tiene precios de un proveedor de datos y el repositorio es público. Guardalo fuera del repo, por ejemplo en `~/cfds-golden/`. El informe sí se puede commitear: no copia precios, solo diferencias, conteos y horas.

## ¿Hace falta pagar TradingView?

**Sí, hace falta un plan pago.** Lo verificamos en la [página de planes de TradingView](https://www.tradingview.com/pricing/) el 30-11-2026: «Chart data export» figura en los planes **Essential, Plus, Premium y Ultimate**, y no en el plan gratis (**Basic**). Un [anuncio de 2019](https://www.tradingview.com/blog/en/export-chart-data-in-csv-14395/) lo limitaba a PRO+ y Premium. Hoy alcanza con el plan pago más barato.

Si tu cuenta es gratis, no pagues solo por esto: avisá en el Issue #945 y lo vemos. Las fórmulas ya se prueban sin TradingView, contra las fórmulas publicadas de Pine y contra TA-Lib (`engine/crates/indicators/tests/reference.rs`, ver `docs/guides/golden-tradingview.md`).

## Qué compara y cómo separa las diferencias

| Parte del informe | Qué compara | Una diferencia significa |
|---|---|---|
| 1. Fórmula | El motor, calculado sobre el **OHLC de TradingView**, contra la columna de TradingView | Un error de fórmula del motor (o de TradingView): las velas son las mismas |
| 2. Precios | El OHLC de TradingView contra nuestras velas de IG con la misma hora de apertura (UTC), y cuánto mueve eso al indicador | Que el broker de TradingView no es IG. Es esperable y **no** es un error del motor |
| 3. Total | El motor sobre nuestras velas contra la columna de TradingView | Lo que se ve al poner los dos gráficos lado a lado: fórmula más precios |

Por cada indicador da: velas comparadas, velas salteadas por calentamiento, velas con valor de un solo lado, diferencia máxima y media, diferencia relativa máxima, cuántas pasan la tolerancia y la **primera** que la pasa, con su hora y los dos valores.

**Calentamiento:** TradingView arranca la EMA y el ATR en la primera vela de **su** historia, y la exportación puede empezar después. Por eso, al principio, se saltean velas. Cuántas no es un número fijo: se deriva del período y de la tolerancia (#954). En cada vela, el suavizado multiplica la diferencia de arranque por `1 − α` (EMA: `α = 2/(N+1)`; ATR de Wilder: `α = 1/N`). Se compara desde el primer valor del motor (vela `N − 1`) más las `k` velas con `seed_gap · (1 − α)^k ≤ rel_tolerance`, los dos en `config/tv_compare.toml` (`seed_gap = 1`: una diferencia de arranque de hasta el 100 %). Con la configuración del repo, la EMA(10) se compara desde la vela 78, el ATR(14) desde la 200 y la EMA(365) desde la 2886: no la incluyas en la primera exportación. El informe dice desde qué vela se comparó cada indicador. La SMA no tiene memoria y se compara desde su primer valor.

**Tolerancia:** relativa, `|motor − TV| / |TV| ≤ 1e-6` (`rel_tolerance` en `config/tv_compare.toml`). TradingView guarda los valores en coma flotante: esa tolerancia deja pasar el redondeo y nada más.

## Qué exportar primero

**El DAX (DE40) en velas de 15 minutos**, con **SMA(50), EMA(10) y ATR(14)**. Es lo que más velas propias tiene en la base hoy (velas de 15m de DE40 desde el 23-11-2026). Así la parte 2 (precios) también tiene con qué compararse.

En TradingView, elegí un **CFD del DAX al contado** de algún broker (buscá «GER40» o «DE40»), no el futuro. Anotá cuál elegiste: va en el informe.

## Paso 1: abrir el gráfico

1. Entrá a TradingView con tu cuenta.
2. Abrí un gráfico del instrumento elegido en **15 minutos**.
3. Tipo de gráfico: **velas** normales (no Heikin Ashi ni Renko). Si el símbolo tiene la opción de horario extendido, dejala como venga, pero anotala.
4. Cargá historia: desplazate hacia la izquierda hasta tener **al menos 1500 velas**, unas dos o tres semanas de 15m. TradingView solo exporta lo que el gráfico tiene cargado. Las primeras 78 no se comparan en la EMA(10) ni las primeras 200 en el ATR(14), y conviene que el resto cubra desde el **23-11-2026** hasta hoy, que es lo que tenemos.

## Paso 2: agregar el script con los indicadores

Así las columnas del CSV tienen nombres fijos (`sma50`, `ema10`, `atr14`) y la herramienta sabe el período de cada una.

1. Abajo, abrí el **Editor de Pine**.
2. Creá un indicador nuevo, borrá lo que trae y pegá esto:

```pine
//@version=5
indicator("CFDsTrader comparar", overlay = true)
plot(ta.sma(close, 50), title = "sma50")
plot(ta.ema(close, 10), title = "ema10")
plot(ta.atr(14), title = "atr14")
```

3. Guardalo y tocá **Agregar al gráfico**. Que el ATR quede en la escala del precio no importa.

Si preferís un indicador incorporado de TradingView (por ejemplo «Moving Average Exponential»), su columna se llama distinto y no dice el período. En ese caso agregá un alias en `[columns]` de `config/tv_compare.toml`, por ejemplo `"EMA" = "ema10"`. Las columnas que no son SMA, EMA ni ATR (volumen, RSI) se listan como «no comparadas».

## Paso 3: exportar el CSV

La [guía oficial](https://www.tradingview.com/support/solutions/43000537255-how-to-export-chart-data/) dice: en la barra de arriba, abrí el menú desplegable del diseño del gráfico (la flecha al lado del nombre del diseño) y elegí **Download chart data…**. Según la versión, también puede decir **Export chart data…** o, en español, «Descargar» o «Exportar datos del gráfico». Después elegí el gráfico y tocá **Download**.

- **Formato de hora:** si el cuadro te deja elegir, elegí **UNIX**. La herramienta también acepta ISO 8601 con zona (`2026-11-24T08:00:00Z`), pero rechaza una hora sin zona porque no sabría si es UTC. La guía oficial no documenta estas opciones, así que si no aparecen, exportá como venga y la herramienta te avisa si la hora no sirve.
- La última vela del gráfico puede estar todavía abierta. Nosotros solo usamos velas cerradas, así que esa vela puede salir distinta: ignorala, o exportá con el mercado cerrado.
- Guardá el archivo fuera del repo, por ejemplo `~/cfds-golden/de40_15m.csv`.

Abrí el CSV con un editor de texto. La primera línea tiene que tener `time`, `open`, `high`, `low` y `close`, y las columnas `sma50`, `ema10` y `atr14`.

## Paso 4: correr la comparación (en el Mac mini)

Solo la fórmula (no usa la base):

```bash
cd ~/CFDsTrader/engine
cargo run -p cfds-ingest --bin tv_compare -- ~/cfds-golden/de40_15m.csv
```

Fórmula, precios y total contra nuestras velas. Lee PostgreSQL, **solo lectura**:

```bash
cd ~/CFDsTrader/engine
set -a; . ../.env; set +a   # DATABASE_URL
cargo run -p cfds-ingest --bin tv_compare -- ~/cfds-golden/de40_15m.csv \
  --instrument DE40 --timeframe 15m \
  --out ../docs/analysis/2026-12-tradingview-de40-15m.md
```

- Sin `--out`, el informe sale por pantalla.
- El programa termina con error (código 1) si alguna fórmula no coincide o si quedó sin velas para comparar.
- Si en «Precios» casi todas las velas aparecen como «Solo en TradingView», las horas no están alineadas: exportaste otro timeframe, o la hora no es la de apertura de la vela. Pegá las primeras dos líneas del CSV en el Issue.

## Paso 5: qué hacer con el resultado

- **La fórmula coincide:** commiteá el informe en `docs/analysis/` con una fila en `docs/analysis/registro-de-resultados.csv`. Anotá el símbolo de TradingView elegido (broker y ticker), el timeframe y la fecha de la exportación. Eso responde el punto del checklist de PR.
- **La fórmula no coincide:** no se corrige a mano. Pegá la tabla de la parte 1 en un Issue nuevo, con la primera vela fuera de tolerancia.
- **Los precios difieren:** es lo esperable con otro broker. Sirve para dimensionar cuánto se mueve un indicador de un feed a otro (por ejemplo, un ATR que difiere un 2 % entre brokers cambia un stop de 1 ATR en ese mismo 2 %).

## Archivos

| Qué | Dónde |
|---|---|
| Lectura del CSV, alineación por hora UTC y comparación (función pura) | `engine/crates/indicators/src/tv_compare.rs` |
| Programa | `engine/crates/ingest/src/bin/tv_compare.rs` |
| Parámetros | `config/tv_compare.toml` |
| Tests con un CSV **sintético** | `engine/crates/indicators/tests/tv_compare.rs`, fixture `tests/fixtures/tv_export_synthetic.csv` (lo genera `tools/verify/make_tv_export_fixture.py`) |
