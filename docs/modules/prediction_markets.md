---
modulo: prediction_markets
ruta: `intelligence/cfds_intel/prediction_markets`
lenguaje: Python
estado: en curso (#1129), apagado hasta aprobar el ADR 0028
resumen: Fotos horarias de mercados binarios públicos de Kalshi (serie KXFED) y Polymarket (etiquetas), solo lectura e informativas.
---

# prediction_markets

## Responsabilidad (única)

- `python -m cfds_intel.prediction_markets` (cron, cada hora): lee los mercados abiertos de las series de Kalshi (`/events`, `/markets` paginado) y de los eventos abiertos de las etiquetas de Polymarket (Gamma API, `/tags/slug`, `/events/keyset` paginado) y guarda una foto por plataforma en `prediction_market_quotes` (`prediction_market_quote.v1`, migración 0071, solo agregar con retención).
- §5b: `retrieved_at` = hora en que terminó la lectura de esa plataforma. Precios con `Decimal`, de 0 a 1. Una respuesta rara hace fallar esa plataforma entera (la otra se guarda igual).
- **No** calcula la probabilidad implícita ni la distribución de la Fed: eso es del gateway (Rust). Nunca crea cuenta ni opera. Informativo, no asesoramiento; no es una señal.
- Todo en `config/prediction_markets.toml`. **Apagado** (`[kalshi] enabled = false`, `[polymarket] enabled = false`) hasta que el dueño apruebe el ADR 0028: no abre ninguna conexión.

## Estado

- Ingesta, contrato y migración (#1129). Ruta `GET /api/v1/prediction-markets` (`gateway_prediction_markets.v1`, probabilidad implícita y rangos de la Fed en Rust, con la curva del Tesoro al lado) (#1130). Panel de Estudios (#1131) aparte.
