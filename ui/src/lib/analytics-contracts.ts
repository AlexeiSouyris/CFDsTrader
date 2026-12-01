/**
 * Tipos de la vista Estudios (#1031). Siguen **exactamente** los contratos del gateway: números
 * como texto decimal, horas UTC. Todo lo calcula el motor; la UI solo lo muestra.
 */

type Utc = string
type Decimal = string

/** Una semana ISO: el valor del año en curso y la banda de los años anteriores. */
export type SeasonalWeek = {
  week: number
  period_end: string | null
  value: Decimal | null
  min: Decimal | null
  max: Decimal | null
  avg: Decimal | null
  years: number
}

export type SeasonalSeries = {
  series_id: string
  title: string
  unit: 'thousand_barrels' | 'thousand_barrels_per_day' | 'percent' | 'bcf'
  year: number | null
  band_from: number | null
  band_to: number | null
  weeks: SeasonalWeek[]
}

export type MonthlyInstrument = {
  instrument_id: string
  /** Del año más nuevo al más viejo; `months` va de enero a diciembre. */
  rows: { year: number; months: (Decimal | null)[] }[]
  stats: { month: number; n: number; mean: Decimal | null; positive: number }[]
}

/** `gateway_seasonality.v1`: respuesta de `GET /api/v1/analytics/seasonality` (#1037). */
export type GatewaySeasonality = {
  as_of: Utc
  label: 'descriptivo, no es un pronóstico'
  eia: {
    source: 'U.S. Energy Information Administration'
    band_years: number
    series: SeasonalSeries[]
  }
  monthly: { years: number; instruments: MonthlyInstrument[] }
}

/** Un lado de la sorpresa: `n` y, si alcanza, el camino promedio y la banda (en %, por hora). */
export type EventGroup = { n: number; mean: Decimal[]; low: Decimal[]; high: Decimal[] }

export type EventStudyEntry = {
  id: string
  kind: 'eia' | 'calendar' | 'fomc'
  title: string
  positive_label: string
  negative_label: string
  results: { instrument_id: string; positive: EventGroup; negative: EventGroup }[]
}

/** `gateway_correlation.v1`: respuesta de `GET /api/v1/analytics/correlation` (#1039). */
export type GatewayCorrelation = {
  as_of: Utc
  label: 'descriptivo, no es una señal'
  windows: number[]
  break_threshold: Decimal
  break_lookback: number
  /** `last_date` null = la serie no tiene datos. */
  series: { id: string; label: string; last_date: string | null }[]
  /** `values`: ρ por ventana (orden de `windows`) o null. */
  pairs: {
    a: string
    b: string
    date: string | null
    values: (Decimal | null)[]
    in_break: boolean
    breaks: string[]
  }[]
}

/** `gateway_event_study.v1`: respuesta de `GET /api/v1/analytics/event-study` (#1038). */
export type GatewayEventStudy = {
  as_of: Utc
  label: 'descriptivo, no es una prueba de hipótesis'
  oos_from: Utc
  hours: number
  band_low_pct: number
  band_high_pct: number
  min_events: number
  studies: EventStudyEntry[]
}
