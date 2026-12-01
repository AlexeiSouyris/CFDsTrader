/**
 * Tipos de la línea de tiempo del gráfico (#1034). Siguen **exactamente**
 * `contracts/gateway_chart_events.v1.schema.json`: decimales como texto y horas UTC. El motor
 * junta los eventos, calcula la sorpresa y el movimiento; la UI solo los muestra.
 */

type Utc = string
type Decimal = string

export type ChartEventKind =
  | 'fomc_statement'
  | 'macro_release'
  | 'eia_release'
  | 'gdelt_spike'
  | 'central_bank_news'
  | 'tradingview_alert'

export type ChartEventSurprise = {
  series_id: string
  reference_period: string
  unit: 'percent' | 'thousands' | 'millions' | 'billions' | 'trillions' | 'level'
  actual: Decimal
  consensus: Decimal
  surprise: Decimal
  consensus_seen_at: Utc
  released_at: Utc
  retrieved_at: Utc
  source_url: string
}

export type ChartEventMacro = {
  country: string | null
  impact: 'low' | 'medium' | 'high'
  forecast_raw: string | null
  previous_raw: string | null
  surprise: ChartEventSurprise | null
  no_surprise_reason:
    | 'unmapped'
    | 'no_consensus'
    | 'no_forecast_value'
    | 'no_actual'
    | 'ambiguous_actual'
    | 'no_previous'
    | 'zero_previous'
    | 'unit_mismatch'
    | 'previous_unit_mismatch'
    | null
}

export type ChartEventMove = {
  reference_end: Utc
  reference_close: Decimal
  after: { bars: number; end: Utc; close: Decimal; change: Decimal; change_pct: Decimal }[]
}

export type ChartEvent = {
  id: string
  kind: ChartEventKind
  /** hora de publicación o disponibilidad: dónde va en el gráfico */
  available_at: Utc
  title: string
  detail: string | null
  source: string
  source_url: string | null
  macro: ChartEventMacro | null
  move: ChartEventMove | null
}

/** `gateway_chart_events.v1`. */
export type GatewayChartEvents = {
  instrument_id: string
  timeframe: '15m' | '1h' | '1d'
  source: 'ig' | 'futures' | 'ibkr'
  from: Utc
  to: Utc
  as_of: Utc
  generated_at: Utc
  move_bars: number[]
  truncated: boolean
  events: ChartEvent[]
}
