/**
 * Lecciones 11.5 a 11.7 (#967): un día real de sesión de los futuros con sus niveles de sesión y el
 * flujo estimado de cada vela. Lo sortea y lo calcula el motor (solo del período de investigación,
 * `cfds_liquidity::session_flow`); la UI solo lo dibuja.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/academy/widgets/session_flow` | `academy_session_flow.v1#/$defs/request` → `academy_session_flow.v1` |
 */
import { request } from '@/lib/paper-api'

/** `academy_session_flow.v1#/$defs/request`. */
export type SessionFlowRequest = { instrument_id?: string | null; seed?: string | null }

export type LevelKind =
  | 'or_high'
  | 'or_low'
  | 'ib_high'
  | 'ib_low'
  | 'on_high'
  | 'on_low'
  | 'pd_high'
  | 'pd_low'
  | 'pd_vah'
  | 'pd_poc'
  | 'pd_val'

export type SessionLevel = {
  kind: LevelKind
  price: string
  window_start: string
  exists_from: string
}

export type FlowCandle = {
  start: string
  open: string
  high: string
  low: string
  close: string
  volume: string | null
}

export type FlowBar = {
  est_delta: string | null
  cum_delta: string | null
  touched: LevelKind[]
  exhaustion: 'sellers' | 'buyers' | null
  divergence: 'bearish' | 'bullish' | null
}

/** `academy_session_flow.v1`. */
export type SessionFlowDay = {
  instrument_id: string
  instruments: string[]
  seed: string
  timeframe: '15m'
  day: string
  open: string
  close: string
  prior_day: string | null
  params: {
    opening_range_minutes: number
    initial_balance_minutes: number
    value_area: string
    touch_tolerance_atr: string
    exhaustion_bars: number
    pivot_strength: number
    atr_period: number
  }
  candles: FlowCandle[]
  atr: (string | null)[]
  levels: SessionLevel[]
  flow: FlowBar[]
}

export const fetchSessionFlow = (req: SessionFlowRequest, signal?: AbortSignal) =>
  request<SessionFlowDay>('/api/v1/academy/widgets/session_flow', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
    signal,
  })

/** El nombre corto de cada nivel, como en la lección 11.5. */
export const LEVEL_NAME: Record<LevelKind, string> = {
  or_high: 'ORB alto',
  or_low: 'ORB bajo',
  ib_high: 'IB alto',
  ib_low: 'IB bajo',
  on_high: 'Overnight alto',
  on_low: 'Overnight bajo',
  pd_high: 'Día anterior alto',
  pd_low: 'Día anterior bajo',
  pd_vah: 'VAH día anterior',
  pd_poc: 'POC día anterior',
  pd_val: 'VAL día anterior',
}

/** Los niveles que ya existen cuando cerró la vela `i`: los que dice el motor, sin recalcular. */
export function levelsAt(day: SessionFlowDay, i: number): SessionLevel[] {
  const c = day.candles[i]
  if (!c) return []
  const end = Date.parse(c.start) + 15 * 60_000
  return day.levels.filter((l) => Date.parse(l.exists_from) <= end)
}
