/**
 * Los cálculos de los widgets «Interactivo» de la Academia (#925), pedidos al motor:
 *
 * | Ruta | Contrato | Lección |
 * |---|---|---|
 * | `GET /api/v1/academy/tools/r?size=&stop=&points=` (o `&money=`) | `academy_tool_r.v1` | 7.1 |
 * | `GET /api/v1/academy/tools/streak?equity=` | `academy_tool_streak.v1` | 7.4 |
 * | `GET /api/v1/academy/tools/daily_vol?instrument=&days=` | `academy_tool_daily_vol.v1` | 6.3 |
 * | `GET /api/v1/academy/tools/alpha_budget` | `academy_tool_alpha_budget.v1` | 10.2 |
 * | `GET /api/v1/academy/tools/edge_filter?sigma=&cost=[&ic=]` | `academy_tool_edge_filter.v1` | 10.2 |
 * | `GET /api/v1/academy/tools/atr?instrument=&period=` | `academy_tool_atr.v1` | 6.1 |
 * | `GET /api/v1/academy/tools/trend_r016` | `academy_tool_trend.v1` | 10.5 |
 * | `GET /api/v1/academy/tools/fvg_placebo` | `academy_tool_fvg_placebo.v1` | 5.4 |
 *
 * La UI no hace cuentas (CLAUDE.md §1): manda los números como texto decimal y muestra lo que
 * vuelve. Decimales siempre como texto.
 */
import { request } from '@/lib/paper-api'

const BASE = '/api/v1/academy/tools'

/** `academy_tool_r.v1`. */
export type RMeasures = {
  size_per_point: string
  stop_points: string
  one_r: string
  points: string
  money: string
  r: string
}

/** `academy_tool_streak.v1#/properties/steps/items`. */
export type StreakStep = {
  n: number
  equity_before: string
  drawdown_pct: string
  factor: string
  risk_pct: string
  risk_money: string
  equity_after: string
  drawdown_after_pct: string
  kill_switch: boolean
}

/** `academy_tool_streak.v1`. */
export type Streak = {
  equity: string
  risk_per_trade_pct: string
  max_drawdown_pct: string
  max_daily_loss_pct: string
  kill_switch_equity: string
  steps: StreakStep[]
}

const q = (params: Record<string, string>) => new URLSearchParams(params).toString()

export const fetchRMeasures = (
  p: { size: string; stop: string } & ({ points: string } | { money: string }),
  signal?: AbortSignal,
) => request<RMeasures>(`${BASE}/r?${q(p)}`, { signal })

export const fetchStreak = (equity: string, signal?: AbortSignal) =>
  request<Streak>(`${BASE}/streak?${q({ equity })}`, { signal })

/** `daily_indicator.v1`: lo guardado por el motor (volatilidad en fracción, ATR en puntos). */
export type DailyIndicator = {
  instrument_id: string
  day: string
  published_at: string
  atr_period: number
  atr: string | null
  realized_vol_window: number
  realized_vol: string | null
}

/** `daily_vol_tercile.v1`. */
export type DailyVolTercile = {
  instrument_id: string
  day: string
  published_at: string
  realized_vol_window: number
  history_years: number
  tercile: 'low' | 'mid' | 'high' | null
}

/** `academy_tool_daily_vol.v1`. */
export type DailyVol = {
  instrument_id: string
  atr_period: number
  realized_vol_window: number
  vol_tercile_years: number
  indicators: DailyIndicator[]
  terciles: DailyVolTercile[]
}

/** `academy_tool_alpha_budget.v1#/properties/ledger/items`. */
export type LedgerRow = {
  date: string
  hypothesis: string
  reference: string
  bet: string
  cost: string
  payout: string
  wealth_before: string
  wealth_after: string
}

/** `academy_tool_alpha_budget.v1` (fracciones, no %). */
export type AlphaBudget = {
  alpha: string
  initial_wealth: string
  start: string
  max_bet: string
  payout: string
  edge_cost_factor: string
  default_ic: string
  wealth: string
  next_bet: string
  next_cost: string
  wealth_after_next: string
  ledger: LedgerRow[]
}

/** `academy_tool_edge_filter.v1`. */
export type EdgeFilter = {
  ic: string
  ic_is_default: boolean
  sigma_h: string
  cost: string
  edge_cost_factor: string
  gross_edge: string
  threshold: string
  passes: boolean
}

export const fetchDailyVol = (instrument: string, days: number, signal?: AbortSignal) =>
  request<DailyVol>(`${BASE}/daily_vol?${q({ instrument, days: String(days) })}`, { signal })

export const fetchAlphaBudget = (signal?: AbortSignal) =>
  request<AlphaBudget>(`${BASE}/alpha_budget`, { signal })

export const fetchEdgeFilter = (
  p: { sigma: string; cost: string; ic?: string },
  signal?: AbortSignal,
) =>
  request<EdgeFilter>(
    `${BASE}/edge_filter?${q(p.ic ? { sigma: p.sigma, cost: p.cost, ic: p.ic } : { sigma: p.sigma, cost: p.cost })}`,
    { signal },
  )

/** `candle.v1` (precios como texto). */
export type ToolCandle = {
  instrument_id: string
  timeframe: string
  start: string
  open: string
  high: string
  low: string
  close: string
  volume: string | null
}

/** `academy_tool_atr.v1`: `atr[i]` es el ATR de `candles[i]`. */
export type AtrSeries = {
  instrument_id: string
  period: number
  candles: ToolCandle[]
  atr: (string | null)[]
}

export const fetchAtr = (instrument: string, period: number, signal?: AbortSignal) =>
  request<AtrSeries>(`${BASE}/atr?${q({ instrument, period: String(period) })}`, { signal })

/** `academy_tool_trend.v1#/properties/series/items/properties/months/items` (fracciones). */
export type TrendMonth = {
  month: string
  trend: string
  trend_stressed: string
  hold: string
  trend_cum: string
  trend_stressed_cum: string
  hold_cum: string
}

/** `academy_tool_trend.v1#/properties/series/items`. */
export type TrendSeries = {
  id: string
  trend_mean: string
  trend_stressed_mean: string
  hold_mean: string
  months: TrendMonth[]
}

/** `academy_tool_trend.v1`. */
export type TrendReport = {
  result_id: 'R016'
  source: string
  currency: 'EUR'
  series: TrendSeries[]
}

export const fetchTrendR016 = (signal?: AbortSignal) =>
  request<TrendReport>(`${BASE}/trend_r016`, { signal })

/** `academy_tool_fvg_placebo.v1#/properties/series/items` (en ATR). */
export type FvgSeries = {
  timeframe: string
  votes: boolean
  mean: string
  band_low: string
  band_high: string
  months: { month: string; d: string }[]
  years: { year: number; mean: string; months: number }[]
}

/** `academy_tool_fvg_placebo.v1`. */
export type FvgReport = {
  result_ids: [string, string]
  source: string
  series: FvgSeries[]
}

export const fetchFvgPlacebo = (signal?: AbortSignal) =>
  request<FvgReport>(`${BASE}/fvg_placebo`, { signal })
