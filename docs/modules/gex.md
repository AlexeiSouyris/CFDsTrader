---
modulo: gex
ruta: `intelligence/cfds_intel/gex`
lenguaje: Python
estado: en curso (#1085), modo archivo (ADR 0026 opción B)
resumen: Exposición gamma (GEX) del SPX desde la cadena de opciones diferida de Cboe: GEX por strike, régimen, zero-gamma, call/put wall y base estimada a US500/ES.
---

# gex

## Responsabilidad (única)

- `python -m cfds_intel.gex snapshot [--file RUTA]` (cron o launchd): en modo archivo (`[source] mode = "file"`, ADR 0026 opción B, aprobada el 01-12-2026) toma el `*.json` más nuevo de `inbox_dir` (fuera del repo) que el dueño guardó desde su navegador, nunca pide nada a Cboe, guarda los contratos en `option_chain_quotes` (`option_chain_quote.v1`) y la foto calculada en `gex_snapshots` (`gex_snapshot.v1`), migración 0067, solo agregar, en una transacción.
- Cálculo (`levels.py`, funciones puras): GEX = OI * gamma * 100 * S² * 0,01 (positivo en calls, negativo en puts), gamma de la fuente o Black-Scholes con la IV del contrato; régimen por el signo del total; zero-gamma por perfil de spot hipotético; call wall, put wall y top-N.
- Base (`basis.py`): cierre propio de 15 m (`candles` para US500, `futures_candles` para ES) en el cierre de contado anterior menos el spot del SPX. Estimación.
- Todo en `config/gex.toml`. Mapa de campos vacío hasta ver el primer archivo real: mientras tanto imprime el inventario de campos (`inventory --file`, claves y tipos sin valores). Guía: `docs/guides/gex-archivo-cboe.md`.
- **No** es señal ni entra en estrategias: contexto descriptivo, con el supuesto de posición de los dealers dicho en la UI.

## Estado

- Ingesta y cálculo (#1085). Ruta `GET /api/v1/gex` (`gateway_gex.v1`, el gateway suma la base a cada nivel) y panel «GEX del SPX» en la vista Liquidez, con líneas opcionales sobre US500 (CFD) y ES (futuros), desde la hora de lectura (#1086). Enlazado desde la lección 11.3.
