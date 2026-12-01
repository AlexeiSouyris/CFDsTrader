/**
 * ¿Y si…? desde el gateway (#1041):
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/whatif` | `whatif_report.v1` (episodios de los shocks, calculados en Python) |
 * | `POST /api/v1/whatif/impact` | `whatif_impact.v1#/$defs/request` → `whatif_impact.v1` |
 *
 * Todo lo calcula el motor (episodios: Python; efecto en paper: riesgo en Rust). La UI solo
 * muestra. No envía ni cambia órdenes.
 */
import { postJson } from '@/lib/academy-api'
import { request } from '@/lib/paper-api'

export interface HorizonDoc {
  horizon: number
  n: number
  insufficient: boolean
  percentiles: { p: number; move_pct: string }[]
  positive_pct: string | null
}

export interface WhatIfShock {
  id: string
  kind: 'oil' | 'rates' | 'vix' | 'index_gap'
  direction: 'up' | 'down'
  threshold: string
  unit: 'pct' | 'bp'
  label: string
  series_id: string
  episodes: { day: string; known_at: string; value: string }[]
  targets: { instrument_id: string; series_id: string; horizons: HorizonDoc[] }[]
}

export interface WhatIfReport {
  config_version: number
  computed_at: string
  horizons: number[]
  percentiles: number[]
  min_episodes: number
  min_gap_sessions: number
  out_of_sample: { series_id: string; start: string }[]
  shocks: WhatIfShock[]
}

export interface Scenario {
  p: number
  move_pct: string
  price: string
  pl_change: string
  stop_crossed: boolean
  pl_change_at_stop: string | null
  margin: string
}

export interface WhatIfImpact {
  shock_id: string
  label: string
  horizon: number
  report_computed_at: string
  as_of: string
  equity: string
  max_daily_loss_pct: string
  daily_loss_used_pct: string
  positions: {
    position_id: string
    instrument_id: string
    side: 'long' | 'short'
    size: string
    last: string
    stop: string
    stop_distance_pct: string
    n: number | null
    insufficient: boolean
    scenarios: Scenario[]
  }[]
  totals: {
    p: number
    pl_change: string
    pl_change_with_stops: string
    daily_loss_after_pct: string
    breaches_daily_loss: boolean
    margin: string
  }[]
}

export const fetchWhatIf = (signal?: AbortSignal) =>
  request<WhatIfReport>('/api/v1/whatif', { signal })
export const fetchImpact = (shockId: string, horizon: number) =>
  postJson<WhatIfImpact>('/api/v1/whatif/impact', { shock_id: shockId, horizon })

/** «−1,25» para mostrar un decimal del contrato. */
export const es = (s: string | null) => (s === null ? '—' : s.replace('-', '−').replace('.', ','))

/** «0 = misma sesión», «1 sesión», «5 sesiones». */
export const horizonLabel = (h: number) =>
  h === 0 ? 'al conocerse' : h === 1 ? '1 sesión después' : `${h} sesiones después`
