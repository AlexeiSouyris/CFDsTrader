# GEX del SPX: guardar el archivo de Cboe a mano (ADR 0026, opción B)

El dueño aprobó el 01-12-2026 la opción B del [ADR 0026](../decisions/0026-fuente-cboe-opciones-gex.md): «B: guardado manual (Recommended)». Ningún programa pide nada a Cboe (Cloudflare responde 403 al lector automático y **no se esquiva**). El dueño guarda el JSON desde su navegador y la ingesta lo lee de una carpeta.

## Todos los días hábiles, antes de las 09:25 de Nueva York

(09:25 ET = 14:25 UTC en invierno, 13:25 UTC en verano; 11:25 / 10:25 en Uruguay/Argentina.)

1. En el navegador, abrí
   `https://cdn.cboe.com/api/global/delayed_quotes/options/_SPX.json`
   (es la misma página que usa la sección «Delayed Quotes» de cboe.com; si muestra un desafío, resolvelo vos como cualquier visita).
2. Guardá la página como JSON (⌘S, formato «Fuente de la página» / «Page Source») en
   `~/cfds-data/cboe/inbox/` con cualquier nombre que termine en `.json`, por ejemplo `spx-2026-12-02.json`.
   La carpeta se crea una vez: `mkdir -p ~/cfds-data/cboe/inbox`.
3. Nada más. El cron (o launchd) del Mac mini corre la ingesta: toma el `*.json` más nuevo, guarda la foto y lo mueve a `~/cfds-data/cboe/done/`. Si no sirve, lo mueve a `~/cfds-data/cboe/rejected/` y lo dice en el log.

Reglas que aplica la ingesta (`config/gex.toml`, `[source]` y `[schedule]`):

- Un archivo guardado **después de las 09:25 de Nueva York** en día hábil se rechaza: el spot de la foto se toma como el cierre de contado anterior y después de la apertura ya no lo es.
- Un archivo con más de `max_file_age_minutes` (360) se rechaza: no es la foto de hoy.
- La foto vale desde `retrieved_at` = la más tardía entre la hora del archivo y la de la ingesta (§5b).
- Las carpetas tienen que estar **fuera del repo** (los datos de Cboe no van a git).

## Primer archivo: llenar `[source.fields]`

Los nombres de los campos del JSON no están documentados y no se inventan. Con `[source.fields]` vacío, la ingesta **no guarda nada**: imprime el inventario de campos (rutas y tipos, **sin valores**) y deja el archivo en la bandeja.

```sh
cd intelligence
uv run python -m cfds_intel.gex inventory --file ~/cfds-data/cboe/inbox/spx-2026-12-02.json
```

Sale algo así (ejemplo con los nombres del fixture sintético, no los de Cboe):

```text
payload.underlying_last: number
payload.contracts: list (largo 16)
payload.contracts[].osi: string
payload.contracts[].oi: number
payload.contracts[].vol: number
payload.contracts[].g: null|number
```

Con eso, el agente llena `[source.fields]` en un PR:

| Campo | Qué es | Del inventario |
|---|---|---|
| `spot_path` | precio del SPX | ruta con puntos al número del subyacente |
| `options_path` | lista de contratos | ruta a la lista (sin `[]`) |
| `symbol` | símbolo OSI del contrato (`SPXW261204C06000000`) | clave dentro de `[]` |
| `open_interest` | interés abierto | clave dentro de `[]` |
| `iv` | volatilidad implícita | clave dentro de `[]` |
| `gamma` | gamma de la fuente (opcional: vacío = Black-Scholes) | clave dentro de `[]` |
| `iv_unit` | `fraction` (0.15) o `percent` (15) | mirando **un** valor a mano, sin pegarlo en el PR |

Si el símbolo no es OSI, el lector falla entero y no guarda nada: hay que avisar en el Issue #1085. Después del merge, el próximo archivo se guarda normal.

## Cron o launchd (Mac mini)

Cron, cada 5 minutos de 12:00 a 15:55 UTC en días hábiles (cubre horario de invierno y de verano; sin archivo nuevo no hace nada):

```cron
*/5 12-15 * * 1-5 cd "RUTA/intelligence" && set -a && . ../.env && set +a && $HOME/.local/bin/uv run python -m cfds_intel.gex snapshot >> ../logs/gex.log 2>&1
```

Como las demás ingestas del Mac mini, `DATABASE_URL` y `CFDS_DATA_MACHINE=1` salen del `.env`. Alternativa con launchd: un agente con `WatchPaths` = `~/cfds-data/cboe/inbox` corre el mismo comando apenas se guarda el archivo.
